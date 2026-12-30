//! Smart-playlist evaluation, caching, and refresh policy.

use super::*;

impl LibraryState {
    /// Note that the library changed.
    ///
    /// Under the library-change policy this is what makes the smart
    /// playlists stale; under the manual policy it changes nothing, because
    /// the user asked for the result to be frozen.
    pub fn note_library_change(&mut self) {
        if self.smart_refresh.policy != SmartRefreshPolicy::Manual {
            self.smart_playlist_cache.clear();
        }
    }

    /// Ask for the smart playlists to be evaluated again.
    ///
    /// This is the manual refresh: the user pressed the button, so the
    /// policy does not get a say. Every cached result is dropped, so the
    /// next visit to any smart playlist runs its query again.
    pub fn request_smart_refresh(&mut self) {
        self.smart_playlist_cache.clear();
        // The visible list is rebuilt, or the view would keep showing the
        // result the refresh was supposed to replace.
        self.displayed_key = None;
    }

    /// Manual refresh freezes membership, but a deleted row must disappear
    /// and a retained row should show the current title and rating.
    pub(super) fn reconcile_smart_tracks(&mut self) {
        self.note_library_change();
        if self.smart_playlist_cache.is_empty() {
            return;
        }
        let tracks: HashMap<_, _> = self.all_tracks.iter().map(|t| (t.id, t)).collect();
        for snapshot in self.smart_playlist_cache.values_mut() {
            snapshot.tracks.retain_mut(|t| {
                if let Some(current) = tracks.get(&t.id) {
                    t.clone_from(current);
                    true
                } else {
                    false
                }
            });
        }
    }

    /// Expire once. Only an expired result currently on screen needs redraw.
    pub(crate) fn expire_smart_playlists(&mut self, now: i64) -> bool {
        if self.smart_refresh.policy != SmartRefreshPolicy::Interval {
            return false;
        }
        let interval = self.smart_refresh.interval_secs();
        let visible = match &self.displayed_key {
            Some((NavItem::SmartPlaylist(id), q, _, _, filter))
                if q.trim().is_empty()
                    && *filter != crate::components::songs_table::QuickFilter::ForYou =>
            {
                Some(*id)
            }
            _ => None,
        };
        let mut redraw = false;
        self.smart_playlist_cache.retain(|id, entry| {
            let expired = now.saturating_sub(entry.evaluated_at) >= interval;
            redraw |= expired && visible == Some(*id);
            !expired
        });
        if redraw {
            self.invalidate_displayed();
        }
        redraw
    }

    pub(crate) fn expire_due_playlists(&mut self) -> bool {
        if self.smart_refresh.policy != SmartRefreshPolicy::Interval {
            return false;
        }
        self.expire_smart_playlists(now_secs())
    }

    pub fn smart_refresh_due(&self) -> bool {
        let now = now_secs();
        self.smart_refresh.policy == SmartRefreshPolicy::Interval
            && self
                .smart_playlist_cache
                .values()
                .any(|s| now.saturating_sub(s.evaluated_at) >= self.smart_refresh.interval_secs())
    }

    /// The tracks a smart playlist matches, evaluated according to the policy.
    ///
    /// The query runs when the policy says it should — the library changed,
    /// the timer is due, or the user asked — and the previous result is
    /// served in between.
    pub fn smart_playlist_tracks(
        &mut self,
        repo: &SmartPlaylistRepo,
        sp: &SmartPlaylist,
        now: i64,
    ) -> Vec<Track> {
        if let Some(snapshot) = self.smart_playlist_cache.get(&sp.id) {
            if self.smart_refresh.policy != SmartRefreshPolicy::Interval
                || now.saturating_sub(snapshot.evaluated_at) < self.smart_refresh.interval_secs()
            {
                return snapshot.tracks.clone();
            }
        }

        let tracks = match repo.evaluate(sp) {
            Ok(tracks) => tracks,
            Err(e) => {
                log::warn!("Could not run the smart playlist: {e}");
                Vec::new()
            }
        };
        self.smart_playlist_cache.insert(
            sp.id,
            SmartPlaylistSnapshot {
                evaluated_at: now,
                tracks: tracks.clone(),
            },
        );
        tracks
    }

    /// Drop every cached smart-playlist result.
    ///
    /// Used when the policy itself changes: the next evaluation must follow
    /// the new rules, not the old ones.
    pub fn clear_smart_cache(&mut self) {
        self.smart_playlist_cache.clear();
        self.invalidate_displayed();
    }

    /// The time of the last evaluation of a smart playlist, if any.
    pub fn smart_playlist_evaluated_at(&self, id: &PlaylistId) -> Option<i64> {
        self.smart_playlist_cache.get(id).map(|s| s.evaluated_at)
    }

    /// Materialise the tracks matched by a smart playlist (editor preview).
    pub fn evaluate_smart(&mut self, repo: &SmartPlaylistRepo, sp: &SmartPlaylist) {
        self.smart_playlist_tracks = repo.evaluate(sp).unwrap_or_default();
    }
}
