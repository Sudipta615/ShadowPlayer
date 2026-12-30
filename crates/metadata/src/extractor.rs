use domain::ids::TrackId;
use domain::models::Track;
use std::fs::File;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum MetadataError {
    #[error("I/O error reading file: {0}")]
    Io(#[from] std::io::Error),
    #[error("Failed to extract metadata")]
    ExtractionFailed,
}

pub struct ExtractedMetadata {
    pub track: Track,
    pub embedded_artwork: Option<(Vec<u8>, String)>,
}

pub fn extract_metadata(path: &Path) -> Result<ExtractedMetadata, MetadataError> {
    extract_metadata_indexed(path, None)
}

/// [`extract_metadata`] with a prebuilt lyric-sidecar index for the scan.
///
/// The library scanner extracts whole album folders; passing the folder's
/// [`crate::lyrics::SidecarLyricsIndex`] turns each track's sidecar check
/// from a full directory walk into a hash lookup.
pub fn extract_metadata_indexed(
    path: &Path,
    sidecars: Option<&crate::lyrics::SidecarLyricsIndex>,
) -> Result<ExtractedMetadata, MetadataError> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    let file_size_bytes = metadata.len();
    // Both parts of the modification time, from the handle that is already
    // open: the scanner compares them to decide whether a file changed, and
    // whole seconds cannot tell an unchanged file from one rewritten within the
    // same second as the last scan.
    let (mtime_unix_secs, mtime_nanos) = metadata
        .modified()
        .map(|t| match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(since_epoch) => (since_epoch.as_secs() as i64, since_epoch.subsec_nanos()),
            // A file dated in the future has no meaningful timestamp.
            Err(_) => (0, 0),
        })
        .unwrap_or((0, 0));

    // One probe for everything cheap: editorial tags, loudness tags, the
    // stream format and the cover art. This used to be two engine calls plus a
    // third `symphonia` probe of the same file in this crate — three opens and
    // three tag parses per scanned file.
    let audio_session::engine::decode::ProbedMetadata {
        tags,
        loudness,
        sample_rate,
        channels,
        bits_per_sample,
        artwork,
    } = audio_session::engine::decode::probe_metadata(path);

    let format_name = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());

    let is_lossless = matches!(
        format_name.as_str(),
        "FLAC" | "WAV" | "AIFF" | "ALAC" | "APE" | "WV" | "TTA" | "DSF" | "DFF"
    );

    let title = tags.title;
    let artist = tags.artist;
    let album = tags.album;
    let duration_secs = tags.duration_secs as f32;
    let genre: Option<String> = (!tags.genre.is_empty()).then_some(tags.genre);
    // A date tag is `1973` or `1973-05-01`; the year is its first four digits.
    let year: Option<u32> = tags.date.chars().take(4).collect::<String>().parse().ok();
    let track_number: Option<u32> = (tags.track_number > 0).then_some(tags.track_number);
    let disc_number: Option<u32> = (tags.disc_number > 0).then_some(tags.disc_number);
    // A container that says nothing about the stream keeps 0 = unknown.
    // Inventing 44.1 kHz / stereo made corrupt or exotic files claim
    // facts they never had (and fed Hi-Res badges, zone rules, and
    // smart rules); every consumer already treats 0 as "not reported"
    // (empty column, no zone match, not hi-res).
    let sample_rate = sample_rate.unwrap_or(0);
    let channels = channels.unwrap_or(0);
    let bitrate_kbps: Option<u32> = bits_per_sample.and_then(|bits| {
        if duration_secs > 0.0 {
            // Computed in `f64`: a sub-second file keeps its fractional
            // duration (the old integer form truncated it to 0 and divided by
            // zero).
            Some((file_size_bytes as f64 * 8.0 / (duration_secs as f64 * 1000.0)) as u32)
        } else if sample_rate > 0 && channels > 0 {
            Some((sample_rate * channels as u32 * bits) / 1000)
        } else {
            // No duration and no stream facts: a bitrate derived from
            // invented values would be fiction.
            None
        }
    });
    // Read tags via lofty once per file, shared between artwork,
    // lyrics presence, and BPM extraction. This eliminates 2 to 3 redundant
    // file opens and tag parses per audio track on disk.
    let lofty_file = lofty::read_from_path(path).ok();

    let embedded_artwork = artwork
        .or_else(|| {
            use lofty::prelude::*;
            let tagged_file = lofty_file.as_ref()?;
            let tag = tagged_file
                .primary_tag()
                .or_else(|| tagged_file.first_tag())?;
            let picture = tag.pictures().first()?;
            let mime = picture
                .mime_type()
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "image/jpeg".to_string());
            Some((picture.data().to_vec(), mime))
        })
        .or_else(|| {
            // A malformed frame earlier in ID3v2 must not hide a later valid
            // attached picture. Recover only APIC; leave all other tags alone.
            let is_mp3 = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"));
            is_mp3.then(|| crate::id3_artwork::read_id3v2_attached_picture(path))?
        });

    // Check lyrics: if lofty already has them or if sidecar exists
    let sidecar = crate::lyrics::sidecar_lyrics_exists_indexed(path, sidecars);
    // Lofty's generic tags omit binary SYLT frames.
    let has_lyrics = sidecar
        || lofty_file
            .as_ref()
            .is_some_and(crate::lyrics::has_embedded_lyrics_in_tagged)
        || (path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
            && crate::lyrics::id3_lyrics(path).is_some());

    let bpm = if let Some(ref tagged) = lofty_file {
        extract_bpm_from_tagged(tagged)
    } else {
        None
    };

    let track_id = TrackId::from_canonical_path(path);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let track = Track {
        id: track_id,
        path: path.to_path_buf(),
        title,
        artist,
        album,
        genre,
        year,
        track_number,
        disc_number,
        duration_secs,
        bpm,
        sample_rate,
        channels,
        format: format_name,
        bitrate_kbps,
        bit_depth: bits_per_sample,
        is_lossless,
        replaygain_track_db: loudness.replaygain_track_db,
        replaygain_track_peak: loudness.replaygain_track_peak,
        // The engine's probe already reads `REPLAYGAIN_ALBUM_GAIN` and the
        // album peak from the file's own tags.
        replaygain_album_db: loudness.replaygain_album_db,
        replaygain_album_peak: loudness.replaygain_album_peak,
        r128_loudness_lufs: loudness.ebu_r128_loudness,
        file_size_bytes,
        mtime_unix_secs,
        mtime_nanos,
        // Filled in by the scanner, which knows the on-disk file.
        content_hash: None,
        // The filesystem's own identity for the file. The handle is already
        // open here, so this costs one `stat` and nothing more.
        file_id: domain::file_identity::file_identity(path).map(|identity| identity.to_key()),
        is_favorite: false,
        rating: 0,
        has_lyrics,
        play_count: 0,
        skip_count: 0,
        last_played_at: None,
        added_at: now,
    };

    // NOTE: lyrics are *not* read here. Scanning touches every changed file, and
    // nothing consumes them at index time; `crate::extract_lyrics` reads them on
    // demand for the track being played.
    Ok(ExtractedMetadata {
        track,
        embedded_artwork,
    })
}

/// Read a track's tempo from an already-opened lofty TaggedFile.
fn extract_bpm_from_tagged(tagged: &lofty::file::TaggedFile) -> Option<u16> {
    use lofty::prelude::*;
    use lofty::tag::ItemKey;

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let raw = tag
        .get(ItemKey::IntegerBpm)
        .and_then(|item| item.value().text())
        .or_else(|| tag.get(ItemKey::Bpm).and_then(|item| item.value().text()))?;
    parse_bpm(raw)
}

/// Parse the tag's textual tempo, tolerating `"128"`, `"128.0"` and `"128 BPM"`.
fn parse_bpm(raw: &str) -> Option<u16> {
    let number: String = raw
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '.')
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let value: f32 = number.parse().ok()?;
    if !value.is_finite() || value <= 0.0 || value > u16::MAX as f32 {
        return None;
    }
    Some(value.round() as u16)
}

/// Resolve a sheet `FILE` name to an audio file *inside* the sheet's
/// directory, or `None`.
///
/// A cue sheet is untrusted input (imported playlists, downloaded rips):
/// its `FILE` entries used to be joined unchecked, so `../../music/x.flac`
/// or a symlink inside the folder indexed audio from outside the scanned
/// library. Names with parent/root components or a different drive are
/// refused outright, and the canonicalised candidate must stay under the
/// canonicalised sheet directory.
fn contained_audio_candidate(parent_dir: &Path, file_name: &str) -> Option<PathBuf> {
    use std::path::Component;
    // Rippers on Windows write backslashes; the engine normalises the
    // same way when it expands a sheet for playback.
    let normalised = file_name.replace('\\', "/");
    let rel = Path::new(&normalised);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let candidate = parent_dir.join(rel);
    if !candidate.is_file() {
        return None;
    }
    let canon_parent = parent_dir.canonicalize().ok()?;
    let canon = candidate.canonicalize().ok()?;
    canon.starts_with(&canon_parent).then_some(candidate)
}

/// Every audio file a standalone `.cue` sheet indexes, contained in the
/// sheet's own directory (multi-file sheets list one file per group of
/// tracks). Falls back to a sibling sharing the sheet's stem when the
/// sheet names no usable file. The scanner uses this to index each album
/// image *either* as CUE tracks *or* as one file, never as both.
pub fn cue_referenced_audios(cue_path: &Path) -> Vec<PathBuf> {
    let Ok(sheet) = audio_session::engine::decode::cue::CueSheet::parse_file(cue_path) else {
        return Vec::new();
    };
    let parent_dir = cue_path.parent().unwrap_or(Path::new("."));

    let mut out: Vec<PathBuf> = Vec::new();
    for name in &sheet.files {
        if let Some(candidate) = contained_audio_candidate(parent_dir, name) {
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    if !out.is_empty() {
        return out;
    }

    let Some(stem) = cue_path.file_stem().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    for ext in &["flac", "wav", "ape", "wv", "mp3", "m4a", "dsf", "dff"] {
        let candidate = parent_dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return vec![candidate];
        }
    }
    Vec::new()
}

/// The (first) audio file a standalone `.cue` sheet indexes, if one can
/// be resolved inside the sheet's directory.
pub fn cue_referenced_audio(cue_path: &Path) -> Option<PathBuf> {
    cue_referenced_audios(cue_path).into_iter().next()
}

/// Extract tracks from a standalone .cue sheet and resolve boundaries to audio files
pub fn extract_cue_metadata(cue_path: &Path) -> Result<Vec<ExtractedMetadata>, MetadataError> {
    extract_cue_metadata_indexed(cue_path, None)
}

/// [`extract_cue_metadata`] with a prebuilt lyric-sidecar index; see
/// [`extract_metadata_indexed`].
pub fn extract_cue_metadata_indexed(
    cue_path: &Path,
    sidecars: Option<&crate::lyrics::SidecarLyricsIndex>,
) -> Result<Vec<ExtractedMetadata>, MetadataError> {
    let sheet = audio_session::engine::decode::cue::CueSheet::parse_file(cue_path)
        .map_err(|_| MetadataError::ExtractionFailed)?;

    let parent_dir = cue_path.parent().unwrap_or(Path::new("."));
    // Resolve each track's own audio file first: multi-file sheets (one
    // WAV per track — common for classical rips) name a FILE per group of
    // tracks, and every track's times are relative to ITS file. The old
    // code used only the sheet's first file for every track, giving the
    // later files' tracks the first file's specs and zero durations.
    // A FILE that escapes the sheet's directory never resolves (see
    // `contained_audio_candidate`); the stem-sibling fallback applies
    // only when the sheet names nothing usable.
    let fallback = cue_referenced_audio(cue_path);
    let resolved: Vec<Option<PathBuf>> = sheet
        .tracks
        .iter()
        .map(|cue_track| {
            let named = cue_track
                .file
                .as_deref()
                .or_else(|| sheet.files.first().map(String::as_str));
            named
                .and_then(|name| contained_audio_candidate(parent_dir, name))
                .or_else(|| fallback.clone())
        })
        .collect();
    if resolved.iter().all(Option::is_none) {
        return Err(MetadataError::ExtractionFailed);
    }
    // One probe per distinct audio file, shared by its tracks.
    type CachedAudioMeta = (Track, Option<(Vec<u8>, String)>);
    let mut meta_cache: std::collections::HashMap<PathBuf, CachedAudioMeta> =
        std::collections::HashMap::new();

    let mut results = Vec::new();
    let track_count = sheet.tracks.len();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    for (idx, cue_track) in sheet.tracks.iter().enumerate() {
        let Some(audio_path) = resolved[idx].clone() else {
            log::warn!(
                "CUE track {} in {} names no usable audio file inside the sheet's folder; skipping",
                cue_track.number,
                cue_path.display()
            );
            continue;
        };
        let entry = match meta_cache.entry(audio_path.clone()) {
            std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let meta = extract_metadata_indexed(&audio_path, sidecars)?;
                slot.insert((meta.track, meta.embedded_artwork))
            }
        };
        let audio_meta = &entry.0;
        let embedded_artwork = &entry.1;

        let start_sec = cue_track.start_time_seconds();
        // The next track bounds this one only when it lives in the same
        // file; at a FILE boundary the bound is this file's own length.
        let end_sec = match resolved.get(idx + 1) {
            Some(Some(next)) if *next == audio_path && idx + 1 < track_count => {
                sheet.tracks[idx + 1].start_time_seconds()
            }
            _ => audio_meta.duration_secs as f64,
        };
        let duration = (end_sec - start_sec).max(0.0) as f32;

        // The sheet is part of the identity. Without it, playback can only
        // guess at the `.cue` filename and silently falls back to playing the
        // whole album image when the guess is wrong.
        let virtual_path =
            domain::cue::format_cue_virtual_path(&audio_path, cue_track.number, cue_path);
        let track_id = TrackId::from_canonical_path(Path::new(&virtual_path));

        let title = cue_track
            .title
            .clone()
            .unwrap_or_else(|| format!("Track {:02}", cue_track.number));
        let artist = cue_track
            .performer
            .clone()
            .or_else(|| sheet.performer.clone())
            .unwrap_or_else(|| audio_meta.artist.clone());
        let album = sheet
            .title
            .clone()
            .unwrap_or_else(|| audio_meta.album.clone());
        let year = sheet
            .date
            .as_ref()
            .and_then(|d| d.parse().ok())
            .or(audio_meta.year);

        let track = Track {
            id: track_id,
            path: PathBuf::from(virtual_path),
            title,
            artist,
            album,
            genre: sheet.genre.clone().or_else(|| audio_meta.genre.clone()),
            year,
            track_number: Some(cue_track.number),
            disc_number: Some(1),
            duration_secs: duration,
            bpm: None,
            sample_rate: audio_meta.sample_rate,
            channels: audio_meta.channels,
            format: format!("CUE+{}", audio_meta.format),
            bitrate_kbps: audio_meta.bitrate_kbps,
            bit_depth: audio_meta.bit_depth,
            is_lossless: audio_meta.is_lossless,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: audio_meta.file_size_bytes,
            mtime_unix_secs: audio_meta.mtime_unix_secs,
            mtime_nanos: audio_meta.mtime_nanos,
            // CUE virtual tracks share one file, so they are never fingerprinted.
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: audio_meta.has_lyrics,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: now,
        };

        results.push(ExtractedMetadata {
            track,
            embedded_artwork: embedded_artwork.clone(),
        });
    }

    if results.is_empty() {
        return Err(MetadataError::ExtractionFailed);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sp_meta_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    /// A minimal 16-bit stereo PCM WAV, 0.1 s at 44.1 kHz.
    fn write_wav(path: &Path) {
        let sr = 44_100u32;
        let frames = sr / 10;
        let mut data = Vec::with_capacity(frames as usize * 4);
        for i in 0..frames {
            let t = i as f32 / sr as f32;
            let sample =
                ((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.3 * i16::MAX as f32) as i16;
            data.extend_from_slice(&sample.to_le_bytes());
            data.extend_from_slice(&sample.to_le_bytes());
        }
        let data_len = data.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&(sr * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&data);
        std::fs::write(path, out).expect("write wav");
    }

    /// The stream facts come from the container, the title from the file name,
    /// and the bitrate is derived — all from one probe.
    #[test]
    fn a_tagless_wav_is_described_by_its_container() {
        let dir = temp_dir("wav");
        let path = dir.join("test_tone.wav");
        write_wav(&path);

        let extracted = extract_metadata(&path).expect("extract");

        assert_eq!(extracted.track.sample_rate, 44_100);
        assert_eq!(extracted.track.channels, 2);
        assert_eq!(extracted.track.title, "test_tone", "falls back to the stem");
        assert!(
            (extracted.track.duration_secs - 0.1).abs() < 0.01,
            "duration came from the header: {}",
            extracted.track.duration_secs
        );
        assert!(extracted.track.bitrate_kbps.is_some());
        assert!(extracted.track.is_lossless);
        assert!(extracted.embedded_artwork.is_none());
        assert!(!extracted.track.id.to_string().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A container that reports nothing about its stream keeps
    /// sample_rate/channels at 0 = unknown, never invented defaults.
    #[test]
    fn unprobeable_files_keep_unknown_stream_facts() {
        let dir = temp_dir("junk");
        let path = dir.join("junk.flac");
        std::fs::write(&path, b"this is not audio at all, just bytes").expect("write junk");

        let extracted = extract_metadata(&path).expect("junk still extracts as placeholders");
        assert_eq!(
            extracted.track.sample_rate, 0,
            "unknown, not invented 44100"
        );
        assert_eq!(extracted.track.channels, 0, "unknown, not invented stereo");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A multi-file sheet (one WAV per track) resolves each track
    /// against its own FILE, with that file's duration bounding it —
    /// the old code mapped every track onto the first file.
    #[test]
    fn multi_file_cue_resolves_each_track_to_its_file() {
        let dir = temp_dir("cue_multi");
        write_wav(&dir.join("one.wav"));
        write_wav(&dir.join("two.wav"));
        let sheet = dir.join("album.cue");
        std::fs::write(
            &sheet,
            "FILE \"one.wav\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\nFILE \"two.wav\" WAVE\n  TRACK 02 AUDIO\n    INDEX 01 00:00:00\n",
        )
        .unwrap();

        let tracks = extract_cue_metadata(&sheet).expect("multi-file sheet extracts");
        assert_eq!(tracks.len(), 2);
        assert!(
            tracks[0].track.path.to_string_lossy().contains("one.wav"),
            "track 1 in one.wav: {}",
            tracks[0].track.path.display()
        );
        assert!(
            tracks[1].track.path.to_string_lossy().contains("two.wav"),
            "track 2 in two.wav: {}",
            tracks[1].track.path.display()
        );
        for t in &tracks {
            assert!(
                t.track.duration_secs > 0.05,
                "duration from its own file: {}",
                t.track.duration_secs
            );
            assert_eq!(t.track.sample_rate, 44_100);
        }
        assert_eq!(
            cue_referenced_audios(&sheet).len(),
            2,
            "scanner must cover both files"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A sheet whose FILE escapes its folder must not index outside
    /// audio, however the path is spelled.
    #[test]
    fn cue_file_paths_cannot_escape_the_sheet_directory() {
        let dir = temp_dir("cue_escape");
        let outside = dir.parent().unwrap().join("outside.wav");
        write_wav(&outside);
        let sheet = dir.join("escape.cue");
        std::fs::write(
            &sheet,
            "FILE \"../outside.wav\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
        )
        .unwrap();

        assert!(
            cue_referenced_audios(&sheet).is_empty(),
            "escaping FILE must not resolve"
        );
        assert!(extract_cue_metadata(&sheet).is_err());

        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Single-file sheets keep working: the next track's index bounds
    /// the current one.
    #[test]
    fn single_file_cue_uses_index_boundaries() {
        let dir = temp_dir("cue_single");
        write_wav(&dir.join("album.wav"));
        let sheet = dir.join("album.cue");
        std::fs::write(
            &sheet,
            "FILE \"album.wav\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    INDEX 01 00:00:04\n",
        )
        .unwrap();

        let tracks = extract_cue_metadata(&sheet).expect("single-file sheet extracts");
        assert_eq!(tracks.len(), 2);
        assert!(
            (tracks[0].track.duration_secs - 4.0 / 75.0).abs() < 0.02,
            "track 1 ends at track 2's index: {}",
            tracks[0].track.duration_secs
        );
        assert!(tracks[1].track.duration_secs > 0.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The size and both mtime parts are recorded for the scanner's
    /// unchanged-file check, and every scan says the same thing twice.
    #[test]
    fn file_facts_are_stable_across_probes() {
        let dir = temp_dir("stable");
        let path = dir.join("song.wav");
        write_wav(&path);

        let first = extract_metadata(&path).expect("extract");
        let second = extract_metadata(&path).expect("extract again");

        assert_eq!(first.track.file_size_bytes, second.track.file_size_bytes);
        assert_eq!(first.track.mtime_unix_secs, second.track.mtime_unix_secs);
        assert_eq!(first.track.mtime_nanos, second.track.mtime_nanos);
        assert!(first.track.mtime_nanos > 0, "sub-second component recorded");
        assert_eq!(
            first.track.id, second.track.id,
            "id is a function of the path"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_fabrication() {
        let error = extract_metadata(Path::new("/nonexistent/definitely-not-here.flac"));
        assert!(matches!(error, Err(MetadataError::Io(_))));
    }
}
