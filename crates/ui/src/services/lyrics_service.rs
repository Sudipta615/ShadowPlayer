//! Lyrics loading, caching and time-synchronisation.
//!
//! Sidecar and embedded lookups share a worker with the file picker.
//! A manual choice applies only to the selected track until reset.
mod worker;
pub(crate) use worker::Request;

use std::collections::{HashMap, VecDeque};
#[cfg(test)]
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

use domain::ids::TrackId;
use domain::models::{SyncedLyricLine, Track};
use lyrics::{find_active_line, interpret_lyrics_text};

/// How many tracks' lyrics to keep. Bounds memory over a long listening
/// session while still making back-and-forth track skips instant.
const CACHE_LIMIT: usize = 128;

/// Where a track's lyrics came from, so the UI can explain itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsSource {
    /// Time-stamped `.lrc` sidecar file.
    Sidecar,
    /// Time-stamped lyrics embedded in the file's tags.
    Tag,
    /// Unsynced lyrics, from either source.
    PlainText,
    /// A manually linked lyric file, timed or plain.
    Manual,
    /// Nothing found.
    None,
}

impl LyricsSource {
    /// Short caption for the lyrics panel.
    pub fn caption(self) -> Option<&'static str> {
        match self {
            LyricsSource::Sidecar => Some("Synced · LRC sidecar"),
            LyricsSource::Tag => Some("Synced · embedded tags"),
            LyricsSource::PlainText => Some("Unsynced lyrics — no timestamps"),
            LyricsSource::Manual => Some("Selected lyrics file"),
            LyricsSource::None => None,
        }
    }

    pub fn has_lyrics(self) -> bool {
        self != LyricsSource::None
    }
}

struct LyricsEntry {
    synced: Arc<[SyncedLyricLine]>,
    plain: Option<Arc<str>>,
    source: LyricsSource,
}

impl LyricsEntry {
    fn missing() -> Self {
        Self {
            synced: Arc::from([]),
            plain: None,
            source: LyricsSource::None,
        }
    }

    /// Build an entry from raw lyric text, deciding synced vs plain.
    fn from_text(text: String, synced_source: LyricsSource) -> Self {
        let (is_synced, lines) = interpret_lyrics_text(&text);
        if is_synced {
            Self {
                synced: Arc::from(lines),
                plain: Some(Arc::from(text)),
                source: synced_source,
            }
        } else {
            Self {
                synced: Arc::from([]),
                plain: Some(Arc::from(text)),
                source: if synced_source == LyricsSource::Manual {
                    LyricsSource::Manual
                } else {
                    LyricsSource::PlainText
                },
            }
        }
    }
}

struct Pending {
    id: TrackId,
    rx: Receiver<Result<Option<worker::Outcome>, String>>,
    saving: bool,
}

/// Service managing sidecar and embedded lyrics loading, caching, and synchronization.
pub struct LyricsService {
    cache: HashMap<TrackId, LyricsEntry>,
    /// Insertion order for bounded eviction.
    order: VecDeque<TrackId>,
    /// At most one tag read in flight, so rapid skipping cannot spawn a thread
    /// per track.
    inflight: Option<Pending>,
    db: Option<database::Database>,
    warning: Option<String>,
    saved: Option<TrackId>,
    /// Number of completed tag reads. Used by tests and diagnostics.
    tag_reads: usize,
}

impl LyricsService {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            order: VecDeque::new(),
            inflight: None,
            db: None,
            warning: None,
            saved: None,
            tag_reads: 0,
        }
    }

    pub(crate) fn with_database(db: database::Database) -> Self {
        Self {
            db: Some(db),
            ..Self::new()
        }
    }

    /// A lookup, dialog or save is still outstanding.
    pub fn is_loading(&self) -> bool {
        self.inflight.is_some()
    }

    pub fn tag_reads(&self) -> usize {
        self.tag_reads
    }

    /// Store an entry, evicting the oldest once the cache is full.
    fn insert(&mut self, id: TrackId, entry: LyricsEntry) {
        if self.cache.insert(id, entry).is_none() {
            self.order.push_back(id);
        }
        while self.order.len() > CACHE_LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.cache.remove(&oldest);
            }
        }
    }

    /// Only the current track needs a read. Completed results always belong
    /// to the ID captured when the request started, even across a skip.
    pub fn ensure_loaded(&mut self, track: &Track) {
        if !self.cache.contains_key(&track.id) {
            self.request(track, Request::Load);
        }
    }

    pub(crate) fn request(&mut self, track: &Track, request: Request) {
        if self.is_loading() {
            return;
        }
        let id = track.id;
        let path = track.path.clone();
        let has = track.has_lyrics;
        let db = self.db.clone();
        let saving = matches!(request, Request::Save(_));
        let (tx, rx) = mpsc::channel();
        let spawn = std::thread::Builder::new()
            .name("lyrics-reader".into())
            .spawn(move || {
                let _ = tx.send(worker::run(db, id, path, has, request, worker::pick_file));
            });
        if let Err(err) = spawn {
            log::warn!("Lyrics worker could not start: {err}");
        }
        self.inflight = Some(Pending { id, rx, saving });
    }

    pub(crate) fn take_warning(&mut self) -> Option<String> {
        self.warning.take()
    }
    pub(crate) fn take_saved(&mut self) -> Option<TrackId> {
        self.saved.take()
    }

    /// A cancelled picker or a failed replacement leaves the displayed lyrics intact.
    pub fn poll(&mut self) -> bool {
        let Some(pending) = self.inflight.take() else {
            return false;
        };
        let id = pending.id;
        match pending.rx.try_recv() {
            Err(TryRecvError::Empty) => {
                self.inflight = Some(pending);
                return false;
            }
            Ok(Ok(None)) => {}
            Ok(Ok(Some(found))) => {
                self.tag_reads += usize::from(found.read_tags);
                self.insert(id, found.entry);
                self.warning = found.warning;
                if pending.saving {
                    self.saved = Some(id);
                }
            }
            failed => {
                self.warning = Some(if let Ok(Err(message)) = failed {
                    message
                } else {
                    tr!("Lyrics could not be loaded.")
                });
                if !self.cache.contains_key(&id) {
                    self.insert(id, LyricsEntry::missing());
                }
            }
        }
        true
    }

    /// Retrieve active synced lines and plain text lyrics as cheap `Arc` handles.
    pub fn get_lyrics_shared(
        &self,
        track_id: &TrackId,
    ) -> (Arc<[SyncedLyricLine]>, Option<Arc<str>>) {
        if let Some(entry) = self.cache.get(track_id) {
            (
                Arc::clone(&entry.synced),
                entry.plain.as_ref().map(Arc::clone),
            )
        } else {
            (Arc::from([]), None)
        }
    }

    /// Retrieve active synced lines and plain text lyrics for track.
    pub fn get_lyrics(&self, track_id: &TrackId) -> (Vec<SyncedLyricLine>, Option<String>) {
        if let Some(entry) = self.cache.get(track_id) {
            (
                entry.synced.to_vec(),
                entry.plain.as_deref().map(str::to_owned),
            )
        } else {
            (Vec::new(), None)
        }
    }

    /// Where the cached lyrics for a track came from, if known yet.
    pub fn source(&self, track_id: &TrackId) -> Option<LyricsSource> {
        self.cache.get(track_id).map(|e| e.source)
    }

    /// The raw text the editor should start from.
    pub fn raw_text(&self, track_id: &TrackId) -> String {
        self.cache
            .get(track_id)
            .and_then(|entry| entry.plain.as_deref().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Find current active synchronized lyric line index for time position.
    pub fn active_index(lines: &[SyncedLyricLine], position_secs: f32) -> Option<usize> {
        find_active_line(lines, position_secs)
    }
}

impl Default for LyricsService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_without_timestamps_is_plain_not_synced() {
        let entry = LyricsEntry::from_text("Just prose\nNo timing".to_string(), LyricsSource::Tag);
        assert_eq!(entry.source, LyricsSource::PlainText);
        assert!(entry.synced.is_empty());
        assert_eq!(entry.plain.as_deref(), Some("Just prose\nNo timing"));
    }

    #[test]
    fn entry_with_timestamps_is_synced() {
        let entry = LyricsEntry::from_text(
            "[00:01.00]Hi\n[00:02.00]There".to_string(),
            LyricsSource::Tag,
        );
        assert_eq!(entry.source, LyricsSource::Tag);
        assert_eq!(entry.synced.len(), 2);
        assert_eq!(LyricsService::active_index(&entry.synced, 1.5), Some(0));
    }

    #[test]
    fn cache_evicts_oldest_entries() {
        let mut service = LyricsService::new();
        let mut ids = Vec::new();
        for _ in 0..(CACHE_LIMIT + 10) {
            let id = TrackId::new();
            ids.push(id);
            service.insert(
                id,
                LyricsEntry::from_text("[00:01.00]x".to_string(), LyricsSource::Sidecar),
            );
        }
        assert_eq!(service.cache.len(), CACHE_LIMIT);
        // The earliest ids are gone, the latest survive.
        assert!(!service.cache.contains_key(&ids[0]));
        assert!(service.cache.contains_key(ids.last().unwrap()));
    }

    #[test]
    fn source_caption_is_absent_when_no_lyrics() {
        assert_eq!(LyricsSource::None.caption(), None);
        assert!(!LyricsSource::None.has_lyrics());
        assert!(LyricsSource::Sidecar.has_lyrics());
    }

    #[test]
    fn private_lyrics_win_and_blank_files_fall_back_to_uslt() {
        let dir = std::env::temp_dir().join(format!("sp_mobile_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let track = test_track(dir.join("Song.mp3"));
        write_mp3_with_lyrics(&track.path, "Embedded");
        let file = dir.join("Song_private.lrc");
        std::fs::write(&file, "Plain mobile text").unwrap();
        let mut service = LyricsService::new();
        service.ensure_loaded(&track);
        wait_for_lyrics(&mut service);
        assert_eq!(service.raw_text(&track.id), "Plain mobile text");
        std::fs::write(&file, " ").unwrap();
        service.request(&track, Request::Automatic);
        wait_for_lyrics(&mut service);
        assert_eq!(service.raw_text(&track.id), "Embedded");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn picker_remembers_only_the_target_and_respects_cancel_reset_and_failure() {
        let dir = std::env::temp_dir().join(format!("sp_pick_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = database::Database::in_memory().unwrap();
        let track = test_track(dir.join("Audio.mp3"));
        let file = dir.join("Unrelated.TXT");
        std::fs::write(&file, "[00:02]Chosen text").unwrap();
        std::fs::write(track.path.with_extension("lrc"), "Automatic").unwrap();
        let run = |request, choice| {
            worker::run(
                Some(db.clone()),
                track.id,
                track.path.clone(),
                false,
                request,
                |_| choice,
            )
        };
        let chosen = run(Request::Choose, Some(file.clone())).unwrap().unwrap();
        assert_eq!(chosen.entry.synced.len(), 1);
        assert!(run(Request::Choose, None).unwrap().is_none());
        assert!(run(Request::Choose, Some(dir.join("missing.lrc"))).is_err());
        let mut next = LyricsService::with_database(db.clone());
        next.ensure_loaded(&track);
        wait_for_lyrics(&mut next);
        assert_eq!(next.source(&track.id), Some(LyricsSource::Manual));
        let other = worker::run(
            Some(db.clone()),
            TrackId::new(),
            track.path.clone(),
            false,
            Request::Load,
            |_| None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(other.entry.plain.as_deref(), Some("Automatic"));
        std::fs::remove_file(&file).unwrap();
        let fallback = run(Request::Load, None).unwrap().unwrap();
        assert!(fallback.warning.is_some());
        assert_eq!(fallback.entry.plain.as_deref(), Some("Automatic"));
        std::fs::write(&file, "New manual").unwrap();
        run(Request::Automatic, None).unwrap();
        assert_eq!(
            run(Request::Load, None)
                .unwrap()
                .unwrap()
                .entry
                .plain
                .as_deref(),
            Some("Automatic")
        );
        run(Request::Choose, Some(file.clone())).unwrap();
        run(Request::Save("Edit".into()), None).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "New manual");
        assert_eq!(
            run(Request::Load, None)
                .unwrap()
                .unwrap()
                .entry
                .plain
                .as_deref(),
            Some("Edit")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    /// Minimal `Track` pointing at a file we control.
    fn test_track(path: PathBuf) -> Track {
        Track {
            id: TrackId::new(),
            path,
            title: "Tagged Track".to_string(),
            artist: "Test".to_string(),
            album: "Test".to_string(),
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            duration_secs: 1.0,
            bpm: None,
            sample_rate: 44100,
            channels: 2,
            format: "MP3".to_string(),
            bitrate_kbps: Some(128),
            bit_depth: None,
            is_lossless: false,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: 0,
            mtime_unix_secs: 0,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: 0,
        }
    }

    fn push_id3_frame(tag: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
        tag.extend_from_slice(id);
        tag.extend_from_slice(&(body.len() as u32).to_be_bytes());
        tag.extend_from_slice(&[0x00, 0x00]); // frame flags
        tag.extend_from_slice(body);
    }

    /// Hand-build a small but valid MP3 carrying a USLT lyrics frame, so the
    /// embedded-tag path can be tested without shipping a binary fixture.
    fn write_mp3_with_lyrics(path: &std::path::Path, lyrics: &str) {
        let mut tag = Vec::new();
        let mut title = vec![0x00]; // ISO-8859-1 encoding byte
        title.extend_from_slice(b"Tagged Track");
        push_id3_frame(&mut tag, b"TIT2", &title);

        let mut uslt = vec![0x00];
        uslt.extend_from_slice(b"eng");
        uslt.push(0x00); // empty content descriptor
        uslt.extend_from_slice(lyrics.as_bytes());
        push_id3_frame(&mut tag, b"USLT", &uslt);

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

        // A handful of MPEG-1 Layer III frames (128 kbps, 44.1 kHz) so the
        // container probe yields a real track.
        for _ in 0..8 {
            out.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            out.extend_from_slice(&[0u8; 413]);
        }

        std::fs::write(path, out).unwrap();
    }

    /// Drain the worker-thread result, waiting briefly for it to land.
    fn wait_for_lyrics(service: &mut LyricsService) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if service.poll() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("embedded lyrics read did not finish in time");
    }

    #[test]
    fn loads_lyrics_embedded_in_file_tags() {
        let dir = std::env::temp_dir().join(format!("sp_lyrics_tag_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("tagged.mp3");
        write_mp3_with_lyrics(
            &audio,
            "[00:04.00]Tagged line one\n[00:09.00]Tagged line two",
        );

        let track = test_track(audio);
        let mut service = LyricsService::new();
        service.ensure_loaded(&track);
        // Nothing is cached synchronously; the read is off-thread by design.
        assert!(service.get_lyrics(&track.id).1.is_none());
        assert!(service.is_loading());

        wait_for_lyrics(&mut service);

        let (lines, plain) = service.get_lyrics(&track.id);
        assert_eq!(lines.len(), 2, "plain={plain:?}");
        assert_eq!(lines[0].start_time_secs, 4.0);
        assert_eq!(lines[1].text, "Tagged line two");
        assert_eq!(service.source(&track.id), Some(LyricsSource::Tag));
        assert_eq!(service.tag_reads(), 1);
    }

    #[test]
    fn a_track_without_lyrics_is_cached_as_resolved_empty() {
        let dir = std::env::temp_dir().join(format!("sp_lyrics_none_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("bare.mp3");
        write_mp3_with_lyrics(&audio, "");

        let track = test_track(audio);
        let mut service = LyricsService::new();
        service.ensure_loaded(&track);
        wait_for_lyrics(&mut service);

        assert_eq!(service.source(&track.id), Some(LyricsSource::None));
        // Resolved: a second call must not kick off another read.
        let reads_before = service.tag_reads();
        service.ensure_loaded(&track);
        assert!(!service.is_loading());
        assert_eq!(service.tag_reads(), reads_before);
    }
}
