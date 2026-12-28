use audio_session::{AudioSession, PlaybackState};
use database::{Database, HistoryRepo, QueueRepo, ScrobbleRepo, TrackRepo};
use domain::ids::TrackId;
use domain::models::{RepeatModeChoice, Track};
use log::{info, warn};
use std::path::PathBuf;
use std::sync::Arc;

use super::{
    sibling_cue_candidates, stream_url_for_path, PlaybackCoordinator, RESTART_SEEK_THRESHOLD_SECS,
};

impl PlaybackCoordinator {
    pub fn new(session: Arc<AudioSession>, db: Database) -> Self {
        let track_repo = TrackRepo::new(db.clone());
        let history_repo = HistoryRepo::new(db.clone());
        let scrobble_repo = ScrobbleRepo::new(db.clone());
        let queue_repo = QueueRepo::new(db.clone());

        // Drop play-history rows that have aged out of the rolling window.
        let _ = history_repo.prune_older_than_window();

        let mut coordinator = Self {
            session,
            _db: db,
            track_repo,
            history_repo,
            scrobble_repo,
            queue_repo,
            queue: Vec::new(),
            queue_playlist: None,
            remaining_seconds: Default::default(),
            unshuffled_queue: None,
            current_index: None,
            current_track: None,
            shuffle: false,
            repeat_mode: RepeatModeChoice::Off,
            listen_secs: 0.0,
            last_position: 0.0,
            play_registered: false,
            history_dirty: false,
            engine_notices: Vec::new(),
            engine_dead_reported: false,
            room_measurement_events: Vec::new(),
            pending_output_device: None,
        };

        coordinator.restore_saved_queue();
        coordinator
    }

    pub fn restore_saved_queue(&mut self) {
        if let Ok(loaded) = self.queue_repo.load_queue() {
            if !loaded.is_empty() {
                info!("Restored {} tracks from saved queue", loaded.len());
                let (saved_idx, saved_id) =
                    self.queue_repo.load_queue_cursor().unwrap_or((None, None));
                let idx = match (saved_idx, saved_id) {
                    (Some(i), Some(id)) if loaded.get(i).is_some_and(|t| t.id == id) => i,
                    (_, Some(id)) => loaded
                        .iter()
                        .position(|t| t.id == id)
                        .or_else(|| saved_idx.filter(|&i| i < loaded.len()))
                        .unwrap_or(0),
                    (Some(i), None) if i < loaded.len() => i,
                    _ => 0,
                };
                self.remaining_seconds.take();
                self.queue = loaded;
                self.queue_playlist = None;
                self.current_index = Some(idx);
                self.current_track = self.queue.get(idx).cloned();
            }
        }
    }

    pub fn queue(&self) -> &[Track] {
        &self.queue
    }

    /// Cache suffix sums once per queue revision. Cursor changes only need a lookup.
    pub fn upcoming_duration_secs(&self) -> f64 {
        let start = self
            .current_index
            .filter(|&i| i < self.queue.len())
            .map_or(0, |i| i + 1);
        let sums = self.remaining_seconds.get_or_init(|| {
            let mut values = vec![0.; self.queue.len() + 1];
            for (i, t) in self.queue.iter().enumerate().rev() {
                values[i] = values[i + 1] + f64::from(t.duration_secs.max(0.));
            }
            values
        });
        sums[start]
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_track.as_ref()
    }

    /// Reflect a rating change in the in-memory queue and current track.
    ///
    /// Ratings are persisted by `TrackRepo`; the coordinator holds its own
    /// clones for playback, and the now-playing card reads those clones. This
    /// keeps the card in step without reloading the queue from disk.
    pub fn update_track_rating(&mut self, id: domain::ids::TrackId, rating: u8) {
        for track in &mut self.queue {
            if track.id == id {
                track.rating = rating;
            }
        }
        if let Some(track) = self.current_track.as_mut() {
            if track.id == id {
                track.rating = rating;
            }
        }
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn is_playing(&self) -> bool {
        self.session.is_playing()
    }

    pub fn is_shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat_mode(&self) -> RepeatModeChoice {
        self.repeat_mode
    }

    pub fn play_list_selection(
        &mut self,
        track: Track,
        tracks: Vec<Track>,
        playlist: Option<domain::ids::PlaylistId>,
    ) {
        self.play_track(track, Some(tracks));
        self.queue_playlist = playlist;
    }

    pub fn playlist_track_removed(&mut self, playlist: domain::ids::PlaylistId, track: TrackId) {
        if self.queue_playlist == Some(playlist) {
            self.remove_tracks(&[track]);
        }
    }

    pub fn play_track(&mut self, track: Track, new_queue: Option<Vec<Track>>) {
        let queue_replaced = new_queue.is_some();
        if let Some(q) = new_queue {
            self.queue = q;
            self.queue_playlist = None;
            self.persist_queue();
        }

        // Find index of track in current queue
        self.current_index = self.queue.iter().position(|t| t.id == track.id);
        if self.current_index.is_none() {
            self.queue.push(track.clone());
            self.current_index = Some(self.queue.len() - 1);
            self.persist_queue();
        }

        // If shuffle is on, permute everything after the chosen track and keep
        // the original order for when shuffle is turned back off.
        if self.shuffle {
            // Snapshot only when there is no snapshot yet. `self.queue` is
            // already a permutation when shuffle is on, so re-snapshotting on
            // every track change replaced the user's real order with a
            // shuffled one — and turning shuffle off could never restore it.
            // A brand new queue does need a fresh snapshot.
            if queue_replaced || self.unshuffled_queue.is_none() {
                self.unshuffled_queue = Some(self.queue.clone());
            }
            self.shuffle_upcoming();
            self.persist_queue();
        } else {
            self.unshuffled_queue = None;
        }

        self.current_track = Some(track.clone());
        self.persist_queue_cursor();
        info!("Playing track: {} - {}", track.title, track.artist);

        self.begin_tracking();
        self.open_and_play_track(&track);

        // Gapless preload of next track
        self.preload_next();
    }

    pub fn play_index(&mut self, index: usize) {
        if index < self.queue.len() {
            let track = self.queue[index].clone();
            self.current_index = Some(index);
            self.current_track = Some(track.clone());
            self.persist_queue_cursor();
            self.begin_tracking();
            self.open_and_play_track(&track);
            self.preload_next();
        }
    }

    pub(super) fn open_and_play_track(&self, track: &Track) {
        // Internet streams are stored as tracks whose path is the URL.
        // They open through the engine's remote-stream source, not the
        // filesystem decoder (which would fail on the "path").
        if let Some(url) = stream_url_for_path(&track.path) {
            self.session
                .open_source(audio_session::engine::AudioSource::Uri(url));
            self.session.play();
            return;
        }
        let path_str = track.path.to_string_lossy();
        let Some(cue) = domain::cue::parse_cue_virtual_path(&path_str) else {
            self.session.open_file(&track.path);
            self.session.play();
            return;
        };

        let real_path = cue.audio_path();

        // Prefer the sheet the row was indexed from. Guessing at the filename
        // is only a fallback for rows written before it was recorded, and it
        // used to fail silently by playing the whole image from 0:00.
        let recorded = cue.sheet_path();
        let mut candidates: Vec<std::path::PathBuf> = Vec::with_capacity(4);
        if let Some(sheet) = &recorded {
            candidates.push(sheet.clone());
        }
        candidates.extend(sibling_cue_candidates(&real_path));

        for sheet in candidates {
            if sheet.exists()
                && self
                    .session
                    .open_cue_track(&real_path, &sheet, cue.track_number)
            {
                self.session.play();
                return;
            }
        }

        warn!(
            "No usable .cue sheet for {} (track {}); playing the whole album image",
            real_path.display(),
            cue.track_number
        );
        self.session.open_file(&real_path);
        self.session.play();
    }

    pub fn toggle_play_pause(&self) {
        if self.session.is_playing() {
            self.session.pause();
        } else if self.session.state() == PlaybackState::Paused {
            self.session.play();
        } else if let Some(ref track) = self.current_track {
            self.open_and_play_track(track);
        } else if let Some(first) = self.queue.first() {
            self.open_and_play_track(first);
        }
    }

    pub fn next(&mut self) {
        if self.queue.is_empty() {
            return;
        }

        // The queue is already permuted when shuffle is on, so advancing is
        // simply "next in the list" in both modes.
        let next_idx = if let Some(curr) = self.current_index {
            if curr + 1 < self.queue.len() {
                curr + 1
            } else if self.repeat_mode == RepeatModeChoice::All {
                if self.shuffle {
                    // Start a fresh shuffled pass.
                    self.shuffle_upcoming_from(0);
                }
                0
            } else {
                // At the end of the queue with repeat off there is nowhere
                // to advance to. Registering the skip first charged the
                // last track with a skip for the crime of finishing.
                return;
            }
        } else {
            0
        };

        // Leaving the current track before it was heard is a skip — but
        // only once an advance actually happens, and never for a
        // same-track restart.
        if self.current_index != Some(next_idx) {
            self.register_skip();
        }

        self.play_index(next_idx);
    }

    pub fn previous(&mut self) {
        if self.queue.is_empty() {
            return;
        }

        // Already into the track: restart it rather than moving to the
        // previous one.
        if self.session.position_secs_compensated() > RESTART_SEEK_THRESHOLD_SECS {
            self.session.seek(0.0);
            return;
        }

        let prev_idx = if let Some(curr) = self.current_index {
            if curr > 0 {
                curr - 1
            } else if self.repeat_mode == RepeatModeChoice::All {
                self.queue.len().saturating_sub(1)
            } else {
                0
            }
        } else {
            0
        };

        // Leaving the current track before it was heard is a skip.
        // Restarting the same track (previous at index 0 with repeat off)
        // is not leaving it, so it must not charge a skip.
        if self.current_index != Some(prev_idx) {
            self.register_skip();
        }

        self.play_index(prev_idx);
    }

    /// Repoint queued tracks after their files were moved on disk.
    ///
    /// Keeps ids, order and the current index — so playback continues — while
    /// making sure the next track is opened from its new location.
    pub fn remap_paths(&mut self, moved: &[(TrackId, PathBuf)]) {
        if moved.is_empty() {
            return;
        }
        // A map, not a scan: this was an O(queue x moved) linear search, which
        // is tens of millions of comparisons when organizing a large library.
        let lookup: std::collections::HashMap<TrackId, &PathBuf> =
            moved.iter().map(|(id, path)| (*id, path)).collect();

        let mut changed = false;
        for track in self.queue.iter_mut() {
            if let Some(new_path) = lookup.get(&track.id) {
                track.path = (*new_path).clone();
                changed = true;
            }
        }
        if let Some(current) = self.current_track.as_mut() {
            if let Some(new_path) = lookup.get(&current.id) {
                current.path = (*new_path).clone();
                changed = true;
            }
        }
        if changed {
            self.persist_queue();
        }
    }

    /// Detach the source from the queue without interrupting playback.
    pub fn clear_queue(&mut self) {
        self.clear_queue_for_state(self.session.state());
    }

    fn clear_queue_for_state(&mut self, state: PlaybackState) {
        self.remaining_seconds.take();
        self.queue.clear();
        self.queue_playlist = None;
        self.current_index = None;
        self.unshuffled_queue = None;
        // The player card, lyrics and listening accounting follow the
        // loaded source independently of its former queue position.
        if state == PlaybackState::Stopped {
            self.current_track = None;
            self.begin_tracking();
        }
        if let Err(e) = self.queue_repo.clear() {
            warn!("Could not clear the saved queue: {e}");
        }
        self.session.clear_playlist();
    }

    pub fn add_to_queue(&mut self, track: Track) {
        self.queue.push(track);
        if self.shuffle {
            // Structural change: drop the saved order so disabling shuffle
            // can't resurrect a stale queue.
            self.unshuffled_queue = None;
        }
        self.persist_queue();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::unit::sample_track;
    use engine::{sink::NoopSink, EngineConfig};

    #[test]
    fn playlist_edits_only_affect_the_queue_started_from_that_playlist() {
        let session =
            Arc::new(AudioSession::with_sink(EngineConfig::default(), Box::new(NoopSink)).unwrap());
        let mut player = PlaybackCoordinator::new(session, Database::in_memory().unwrap());
        let first = sample_track(TrackId::new(), "First");
        let second = sample_track(TrackId::new(), "Second");
        let playlist = domain::ids::PlaylistId::new();
        let tracks = vec![first.clone(), second.clone()];
        player.play_list_selection(first.clone(), tracks.clone(), Some(playlist));
        player.playlist_track_removed(domain::ids::PlaylistId::new(), second.id);
        assert_eq!(player.queue().len(), 2);
        player.playlist_track_removed(playlist, second.id);
        assert_eq!(player.queue().len(), 1);
        player.play_track(first, Some(tracks));
        player.playlist_track_removed(playlist, second.id);
        assert_eq!(player.queue().len(), 2);
    }

    #[test]
    fn library_removal_prunes_all_copies_and_restored_order() {
        let session =
            Arc::new(AudioSession::with_sink(EngineConfig::default(), Box::new(NoopSink)).unwrap());
        let mut player = PlaybackCoordinator::new(session, Database::in_memory().unwrap());
        let old = sample_track(TrackId::new(), "Old");
        let current = sample_track(TrackId::new(), "Current");
        let removed = sample_track(TrackId::new(), "Removed");
        let kept = sample_track(TrackId::new(), "Kept");
        for track in [&old, &current, &removed, &kept] {
            player.track_repo.upsert(track).unwrap();
        }
        player.queue = vec![
            old.clone(),
            current.clone(),
            removed.clone(),
            kept.clone(),
            removed.clone(),
        ];
        player.current_index = Some(1);
        player.current_track = Some(current.clone());
        player.shuffle = true;
        player.unshuffled_queue = Some(player.queue.clone());
        player.persist_queue();
        assert_eq!(player.upcoming_duration_secs(), 540.0);
        player.track_repo.delete(&removed.id).unwrap();
        player.track_repo.delete(&old.id).unwrap();
        player.remove_tracks(&[removed.id, old.id]);
        assert_eq!(player.current_index(), Some(0));
        assert_eq!(player.current_track().unwrap().id, current.id);
        assert_eq!(player.upcoming_duration_secs(), 180.0);
        assert_eq!(player.queue()[1].id, kept.id);
        assert_eq!(
            player.queue_repo.load_queue_cursor().unwrap(),
            (Some(0), Some(current.id))
        );
        player.set_shuffle(false);
        assert_eq!(player.queue().len(), 2);
        assert_eq!(player.queue_repo.load_queue().unwrap()[1].id, kept.id);
        player.remove_from_queue(1);
        assert_eq!(player.upcoming_duration_secs(), 0.0);
        assert_eq!(player.current_track().unwrap().id, current.id);
        player.remove_tracks(&[current.id]);
        assert!(player.current_track().is_none());
        assert!(player.queue_repo.load_queue().unwrap().is_empty());
    }

    #[test]
    fn clear_keeps_the_loaded_song_until_a_new_selection_rebuilds_the_queue() {
        let session =
            Arc::new(AudioSession::with_sink(EngineConfig::default(), Box::new(NoopSink)).unwrap());
        let db = Database::in_memory().unwrap();
        let mut player = PlaybackCoordinator::new(session, db);
        let first = sample_track(TrackId::new(), "First");
        let second = sample_track(TrackId::new(), "Second");
        let third = sample_track(TrackId::new(), "Third");
        for track in [&first, &second, &third] {
            player.track_repo.upsert(track).unwrap();
        }
        for state in [
            PlaybackState::Playing,
            PlaybackState::Paused,
            PlaybackState::Buffering,
        ] {
            player.queue = vec![first.clone(), second.clone(), third.clone()];
            player.current_index = Some(1);
            player.current_track = Some(second.clone());
            player.unshuffled_queue = Some(player.queue.clone());
            player.persist_queue();
            player.listen_secs = 17.0;
            player.last_position = 54.0;
            assert!(player.upcoming_duration_secs() > 0.0);
            player.clear_queue_for_state(state);
            assert_eq!(player.current_track().unwrap().id, second.id);
            assert_eq!(player.current_index(), None);
            assert_eq!(player.listen_secs, 17.0);
            assert_eq!(player.last_position, 54.0);
            assert_eq!(player.upcoming_duration_secs(), 0.0);
            assert!(player.queue().is_empty());
            assert!(player.unshuffled_queue.is_none());
            assert!(player.queue_repo.load_queue().unwrap().is_empty());
        }
        player.play_track(first.clone(), Some(vec![first.clone(), second, third]));
        assert_eq!(player.current_track().unwrap().id, first.id);
        assert_eq!(player.current_index(), Some(0));
        assert_eq!(player.queue().len(), 3);
        assert_eq!(player.upcoming_duration_secs(), 360.0);
    }
}
