//! Embedded lyric read-back.
//!
//! Lyrics live in a different tag item depending on the container, and the
//! tag reader that ships with the decoder only understands Vorbis comments:
//! a FLAC with a `LYRICS` field came through, while an MP3 carrying the very
//! common `USLT` frame came back empty. [`lofty`] maps them all onto
//! [`ItemKey::Lyrics`] (`USLT`, `LYRICS`, `©lyr`, …), so it is the one reader
//! used here.
//!
//! Timed lyrics are a second, separate item: ID3v2 stores them in `SYLT`
//! (a list of `(timestamp, text)` pairs) rather than in `USLT` prose. Those are
//! rendered back out as LRC, so a file with synchronized lyrics scrolls with the
//! music instead of showing nothing at all.
//!
//! Reading tags is a header-only operation: no audio is decoded.

use std::path::Path;

use lofty::id3::v2::{
    ExtendedTextFrame, FrameFlags, Id3v2Version, SyncTextContentType, SynchronizedTextFrame,
    TimestampFormat, UnsynchronizedTextFrame,
};
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag};

/// Read lyrics embedded in a file's tags, if any.
///
/// Timed (`SYLT`) lyrics are converted to LRC and are preferred over unsynced
/// prose when both are present: a file that carries timed lyrics is a file whose
/// author wanted them to scroll. The value is returned verbatim otherwise;
/// callers decide whether it is timed (LRC) or plain prose.
pub fn extract_lyrics(path: &Path) -> Option<String> {
    let tagged = match lofty::read_from_path(path) {
        Ok(tagged) => tagged,
        Err(e) => {
            // Not silent any more: an unreadable header is worth knowing about
            // when a track turns up without lyrics.
            log::debug!("Could not read tags from {}: {e}", path.display());
            return id3_lyrics(path);
        }
    };

    extract_lyrics_from_tagged(&tagged, path)
}

/// Extract lyrics from an already-opened lofty TaggedFile, avoiding redundant disk I/O.
pub fn extract_lyrics_from_tagged(tagged: &lofty::file::TaggedFile, path: &Path) -> Option<String> {
    // Timed lyrics win, then unsynced prose from the primary or any other tag.
    if let Some(lrc) = id3_lyrics(path) {
        return Some(lrc);
    }
    if let Some(tag) = tagged.primary_tag() {
        if let Some(text) = lyrics_in(tag) {
            return Some(text);
        }
    }
    tagged.tags().iter().find_map(lyrics_in)
}

/// Check if an already-opened TaggedFile contains embedded lyrics without reading from disk again.
pub fn has_embedded_lyrics_in_tagged(tagged: &lofty::file::TaggedFile) -> bool {
    if let Some(tag) = tagged.primary_tag() {
        if lyrics_in(tag).is_some() {
            return true;
        }
    }
    tagged.tags().iter().any(|t| lyrics_in(t).is_some())
}

/// Whether a track has any lyrics the player would show: embedded in its tags
/// or in a sidecar file beside it.
///
/// The scanner stores this as `tracks.has_lyrics`, because evaluating a smart
/// playlist must not open every matching file. The check is deliberately the
/// same two sources the lyrics panel reads, so the rule and the panel cannot
/// disagree about what "has lyrics" means.
pub fn has_lyrics(path: &Path) -> bool {
    extract_lyrics(path).is_some() || sidecar_lyrics_exists(path)
}

/// Per-directory index of lyric-sidecar stems, built with one `read_dir`.
///
/// The scanner asks "has a sidecar?" for every track it extracts, and the
/// direct check walks the whole album folder each time — O(tracks²) per
/// folder on the scan hot path. Building this once per directory (the
/// scanner keeps one per folder for the duration of a scan) reduces that
/// to one listing per folder plus a hash lookup per track.
#[derive(Debug, Default)]
pub struct SidecarLyricsIndex {
    dir: std::path::PathBuf,
    /// Lower-cased stems of `.lrc`/`.txt` files in `dir`.
    stems: std::collections::HashSet<String>,
}

impl SidecarLyricsIndex {
    /// List `dir` once and remember which lyric sidecars live there.
    pub fn for_dir(dir: &Path) -> Self {
        let mut stems = std::collections::HashSet::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let is_file = entry.file_type().map(|t| t.is_file()).unwrap_or(false);
                if !is_file {
                    continue;
                }
                let path = entry.path();
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if !ext.eq_ignore_ascii_case("lrc") && !ext.eq_ignore_ascii_case("txt") {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    stems.insert(stem.to_lowercase());
                }
            }
        }
        Self {
            dir: dir.to_path_buf(),
            stems,
        }
    }

    /// Whether a sidecar for this song is in the indexed directory.
    /// A song from any other directory is not answered from this index —
    /// the caller falls back to the direct check for it.
    pub fn contains(&self, song_path: &Path) -> bool {
        if song_path.parent() != Some(self.dir.as_path()) {
            return false;
        }
        match song_path.file_stem().and_then(|s| s.to_str()) {
            Some(stem) => domain::text::lyric_stems(stem)
                .iter()
                .any(|key| self.stems.contains(key)),
            None => false,
        }
    }
}

/// [`sidecar_lyrics_exists`] answered from a prebuilt per-directory index
/// when the song lives in that directory; the direct walk otherwise.
pub fn sidecar_lyrics_exists_indexed(song_path: &Path, index: Option<&SidecarLyricsIndex>) -> bool {
    match index {
        Some(index) if song_path.parent() == Some(index.dir.as_path()) => index.contains(song_path),
        _ => sidecar_lyrics_exists(song_path),
    }
}

/// Whether a `.lrc` or `.txt` lyric file with this song's stem exists beside it.
///
/// Case-insensitive, matching `lyrics::find_sidecar_lyrics`: `Song.FLAC` may
/// be accompanied by `song.LRC`.
pub(crate) fn sidecar_lyrics_exists(song_path: &Path) -> bool {
    if song_path.with_extension("lrc").is_file() {
        return true;
    }
    song_path
        .parent()
        .is_some_and(|dir| SidecarLyricsIndex::for_dir(dir).contains(song_path))
}

/// Read an ID3v2 `SYLT` frame and render it as LRC text.
///
/// `lofty` keeps `SYLT` as an opaque binary frame and does not expose the
/// containing ID3v2 tag, so the frame is located here with a small ID3v2 header
/// walk — and then handed to `lofty`'s own `SynchronizedTextFrame::parse` for the
/// encoding/UTF-16/terminator work, rather than re-implementing that.
fn synced_lyrics(path: &Path, data: &[u8]) -> Option<String> {
    let frame = match SynchronizedTextFrame::parse(data, FrameFlags::default()) {
        Ok(frame) => frame,
        Err(e) => {
            log::warn!("{} has an unreadable SYLT frame: {e}", path.display());
            return None;
        }
    };

    // Only lyrics are lyrics: the same frame type also carries chords and
    // trivia, which should not be rendered as the song's words.
    if frame.content_type != SyncTextContentType::Lyrics || frame.content.is_empty() {
        return None;
    }
    // MPEG-frame timestamps would need the file's frame rate to convert; treat
    // them as unavailable rather than inventing a timeline.
    if frame.timestamp_format != TimestampFormat::MS {
        log::debug!(
            "{} has SYLT lyrics in MPEG-frame units, which cannot be converted to a timeline",
            path.display()
        );
        return None;
    }

    let mut out = String::new();
    for (ms, text) in &frame.content {
        let total_secs = *ms as f64 / 1000.0;
        let minutes = (total_secs / 60.0).floor() as u64;
        let seconds = total_secs - (minutes as f64 * 60.0);
        // LRC's `mm:ss.xx` form.
        out.push_str(&format!("[{minutes:02}:{seconds:05.2}]{text}\n"));
    }
    Some(out)
}

/// Read individual frames even when conversion of the complete tag failed.
/// Prefer a valid timed frame, then standard prose, then custom lyric fields.
///
/// ID3v2.3 and ID3v2.4 frames only (ID3v2.2's three-character frames predate
/// `SYLT` in practice). Whole-tag unsynchronisation is undone, because the frame
/// bodies are stored unsynchronised in that case.
pub(crate) fn id3_lyrics(path: &Path) -> Option<String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();

    let mut header = [0u8; 10];
    file.read_exact(&mut header).ok()?;
    if &header[..3] != b"ID3" {
        return None;
    }
    let major = header[3];
    if major != 3 && major != 4 {
        return None;
    }
    let unsynchronised = header[5] & 0x80 != 0;
    let size = synchsafe_u32(&header[6..10])? as usize;

    // Security check: cap tag body size to 16MB and never allocate more than the file size
    // to prevent memory exhaustion / DoS attacks from crafted headers.
    const MAX_SAFE_TAG_SIZE: usize = 16 * 1024 * 1024;
    if size > file_len as usize || size > MAX_SAFE_TAG_SIZE {
        return None;
    }

    let mut body = vec![0u8; size];
    file.read_exact(&mut body).ok()?;
    if unsynchronised {
        // 0xFF followed by 0x00 is an escaped 0xFF (or 0x00) in the stream.
        let mut plain = Vec::with_capacity(body.len());
        let mut i = 0;
        while i < body.len() {
            plain.push(body[i]);
            if body[i] == 0xFF && body.get(i + 1) == Some(&0x00) {
                i += 2;
            } else {
                i += 1;
            }
        }
        body = plain;
    }

    let version = if major == 3 {
        Id3v2Version::V3
    } else {
        Id3v2Version::V4
    };
    let mut plain = None;
    let mut custom = None;
    let mut pos = 0usize;
    while pos + 10 <= body.len() {
        let id = &body[pos..pos + 4];
        // A zero id marks the padding at the end of the tag.
        if id == [0, 0, 0, 0] {
            break;
        }
        let frame_size = if major == 4 {
            match synchsafe_u32(&body[pos + 4..pos + 8]) {
                Some(size) => size as usize,
                None => break,
            }
        } else {
            u32::from_be_bytes([body[pos + 4], body[pos + 5], body[pos + 6], body[pos + 7]])
                as usize
        };
        if frame_size == 0 {
            pos += 10;
            continue;
        }
        let start = pos + 10;
        let end = start.checked_add(frame_size)?;
        if end > body.len() {
            break;
        }
        let mut payload = &body[start..end];
        // Skip compressed/encrypted frames and frames with extra format fields.
        if body[pos + 9] == 0 {
            match id {
                b"SYLT" => {
                    if let Some(text) = synced_lyrics(path, payload) {
                        return Some(text);
                    }
                }
                b"USLT" if plain.is_none() => {
                    if let Ok(Some(frame)) =
                        UnsynchronizedTextFrame::parse(&mut payload, FrameFlags::default(), version)
                    {
                        plain = nonempty(&frame.content);
                    }
                }
                b"TXXX" if custom.is_none() => {
                    if let Ok(Some(frame)) =
                        ExtendedTextFrame::parse(&mut payload, FrameFlags::default(), version)
                    {
                        if ["LYRICS", "UNSYNCEDLYRICS", "SYNCEDLYRICS"]
                            .iter()
                            .any(|k| frame.description.trim().eq_ignore_ascii_case(k))
                        {
                            custom = nonempty(&frame.content);
                        }
                    }
                }
                _ => {}
            }
        }
        pos = end;
    }
    plain.or(custom)
}

fn nonempty(text: &str) -> Option<String> {
    let text = text.trim_matches(char::from(0)).trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Decode an ID3v2 synchsafe integer (7 bits per byte).
fn synchsafe_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.len() != 4 || bytes.iter().any(|b| b & 0x80 != 0) {
        return None;
    }
    Some(
        ((bytes[0] as u32) << 21)
            | ((bytes[1] as u32) << 14)
            | ((bytes[2] as u32) << 7)
            | (bytes[3] as u32),
    )
}

/// Pull a non-empty `Lyrics` item out of one tag.
fn lyrics_in(tag: &Tag) -> Option<String> {
    [ItemKey::Lyrics, ItemKey::UnsyncLyrics]
        .into_iter()
        .flat_map(|key| tag.get_strings(key))
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod extra_tests {
    use super::*;
    #[test]
    fn blank_tag_does_not_hide_a_second_language() {
        let mut tag = Tag::new(lofty::tag::TagType::VorbisComments);
        tag.insert_text(ItemKey::Lyrics, " ".into());
        tag.insert_text(ItemKey::UnsyncLyrics, "Other language".into());
        assert_eq!(lyrics_in(&tag).as_deref(), Some("Other language"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hand-build a small but valid MP3 carrying a USLT lyrics frame, so the
    /// embedded-tag path can be tested without shipping a binary fixture.
    fn write_mp3(name: &str, tag_id: &[u8; 4], body: &[u8]) -> std::path::PathBuf {
        let mut tag = Vec::new();
        tag.extend_from_slice(tag_id);
        tag.extend_from_slice(&(body.len() as u32).to_be_bytes());
        tag.extend_from_slice(&[0x00, 0x00]); // frame flags
        tag.extend_from_slice(body);

        let mut out = Vec::new();
        out.extend_from_slice(b"ID3");
        out.extend_from_slice(&[0x03, 0x00, 0x00]); // v2.3, no flags
        let size = tag.len() as u32;
        out.extend_from_slice(&[
            ((size >> 21) & 0x7f) as u8,
            ((size >> 14) & 0x7f) as u8,
            ((size >> 7) & 0x7f) as u8,
            (size & 0x7f) as u8,
        ]);
        out.extend_from_slice(&tag);

        // A handful of MPEG-1 Layer III frames (128 kbps, 44.1 kHz) so the file
        // looks like real audio to any other reader.
        for _ in 0..8 {
            out.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            out.extend_from_slice(&[0u8; 413]);
        }

        let dir = std::env::temp_dir().join(format!("sp_meta_lyrics_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.mp3"));
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn reads_uslt_lyrics_from_an_mp3() {
        let mut body = vec![0x00]; // ISO-8859-1 encoding byte
        body.extend_from_slice(b"eng");
        body.push(0x00); // empty content descriptor
        body.extend_from_slice(b"[00:04.00]Tagged line one\n[00:09.00]Tagged line two");
        let path = write_mp3("uslt", b"USLT", &body);

        let lyrics = extract_lyrics(&path).expect("USLT lyrics should be found");
        assert!(lyrics.contains("Tagged line one"));
    }

    #[test]
    fn recovers_standard_and_custom_frames_independently() {
        let path = write_mp3("custom", b"TXXX", b"\0LYRICS\0Custom text");
        assert_eq!(extract_lyrics(&path).as_deref(), Some("Custom text"));
        assert!(crate::extract_metadata(&path).unwrap().track.has_lyrics);
        let path = write_mp3("raw", b"USLT", b"\0eng\0Plain text");
        assert_eq!(id3_lyrics(&path).as_deref(), Some("Plain text"));
        let path = write_mp3("not_lyrics", b"TXXX", b"\0Other\0Ignore me");
        assert_eq!(extract_lyrics(&path), None);
    }

    #[test]
    fn a_file_without_lyrics_returns_none() {
        let mut body = vec![0x00];
        body.extend_from_slice(b"Just a title");
        let path = write_mp3("title_only", b"TIT2", &body);
        assert_eq!(extract_lyrics(&path), None);
    }

    #[test]
    fn missing_file_returns_none() {
        assert_eq!(extract_lyrics(Path::new("/nonexistent/nope.flac")), None);
    }

    /// `SYLT` is where MP3s keep *timed* lyrics. It arrived as an opaque binary
    /// frame and was never read, so those files showed no lyrics at all.
    #[test]
    fn reads_sylt_timed_lyrics_as_lrc() {
        let mut body = vec![0x00]; // ISO-8859-1 encoding byte
        body.extend_from_slice(b"eng");
        body.push(0x02); // timestamp unit: milliseconds
        body.push(0x01); // content type: lyrics
        body.push(0x00); // empty description
        for (ms, text) in [(4_000u32, "First line"), (9_500, "Second line")] {
            body.extend_from_slice(text.as_bytes());
            body.push(0x00);
            body.extend_from_slice(&ms.to_be_bytes());
        }
        let path = write_mp3("sylt", b"SYLT", &body);

        assert!(crate::extract_metadata(&path).unwrap().track.has_lyrics);
        let lyrics = extract_lyrics(&path).expect("SYLT lyrics should be found");
        assert!(lyrics.contains("[00:04.00]First line"), "got {lyrics}");
        assert!(lyrics.contains("[00:09.50]Second line"), "got {lyrics}");
    }

    /// The per-directory sidecar index the scanner builds once per folder:
    /// case-insensitive stems, and no answers for songs in other folders.
    #[test]
    fn sidecar_index_matches_case_insensitively_and_stays_in_its_dir() {
        let dir = std::env::temp_dir().join(format!("sp_sidecar_idx_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Song One.LRC"), b"[00:01.00]hi").unwrap();
        std::fs::write(dir.join("notes.txt"), b"liner notes").unwrap();

        std::fs::write(dir.join("Another_private.LRC"), b"plain").unwrap();
        let index = SidecarLyricsIndex::for_dir(&dir);
        assert!(index.contains(&dir.join("another.mp3")));
        assert!(sidecar_lyrics_exists(&dir.join("another.mp3")));
        assert!(index.contains(&dir.join("song one.flac")));
        assert!(index.contains(&dir.join("SONG ONE.mp3")));
        assert!(index.contains(&dir.join("notes.flac")));
        assert!(!index.contains(&dir.join("other.flac")));
        // A song elsewhere is not answered from this index.
        assert!(!index.contains(Path::new("/elsewhere/song one.flac")));
        assert!(sidecar_lyrics_exists_indexed(
            &dir.join("song one.flac"),
            Some(&index)
        ));
        assert!(!sidecar_lyrics_exists_indexed(
            &dir.join("other.flac"),
            Some(&index)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same frame type also carries chords and trivia; those are not words.
    #[test]
    fn non_lyric_sylt_content_is_ignored() {
        let mut body = vec![0x00];
        body.extend_from_slice(b"eng");
        body.push(0x02); // milliseconds
        body.push(0x05); // content type: chord
        body.push(0x00);
        body.extend_from_slice(&1_000u32.to_be_bytes());
        body.extend_from_slice(b"Cmaj7");
        body.push(0x00);
        let path = write_mp3("sylt_chords", b"SYLT", &body);

        assert_eq!(extract_lyrics(&path), None);
    }
}
