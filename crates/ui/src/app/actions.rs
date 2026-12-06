use super::*;

impl ShadowPlayerApp {
    /// Close whatever dialog is in front, innermost first.
    ///
    /// Escape used to close only four of the thirteen overlays (search, help,
    /// new playlist, track properties, EQ) and left the rest — bit-perfect,
    /// AutoEq, the playlist and smart-playlist editors, duplicates, organize,
    /// the plugin rack — open with no keyboard way out. One press closes one
    /// layer, so Escape never tears down the whole UI at once.
    pub(super) fn dismiss_foreground_overlay(&mut self) {
        // A pending destructive confirmation is the frontmost layer:
        // Escape cancels it (and never confirms).
        if self.app_state.pending_confirm.is_some() {
            self.app_state.pending_confirm = None;
        } else if self.dsp_state.autoeq.is_open {
            self.dsp_state.autoeq.is_open = false;
        } else if self.app_state.bit_perfect_modal_open {
            self.app_state.bit_perfect_modal_open = false;
        } else if self.duplicates.is_open {
            self.duplicates.is_open = false;
        } else if self.organize.is_open {
            self.organize.is_open = false;
        } else if self.app_state.edit_track.is_open {
            self.app_state.edit_track.is_open = false;
        } else if self.smart_playlist_editor.is_open {
            self.smart_playlist_editor.is_open = false;
        } else if self.app_state.playlist_editor.is_open {
            self.app_state.playlist_editor.is_open = false;
        } else if self.app_state.track_properties_open {
            self.app_state.track_properties_open = false;
        } else if self.app_state.open_playlist_editor {
            self.app_state.open_playlist_editor = false;
        } else if self.dsp_state.clap_rack.is_open {
            self.dsp_state.clap_rack.is_open = false;
        } else if self.dsp_state.eq_panel.is_open {
            self.dsp_state.eq_panel.is_open = false;
        } else if self.app_state.right_overlay_open {
            self.app_state.right_overlay_open = false;
        } else if self.app_state.command_palette_open {
            self.app_state.command_palette_open = false;
        } else if !self.app_state.search_query.is_empty() {
            self.app_state.search_query.clear();
            self.refresh_view();
        }
    }

    /// Execute a main-menu-bar choice. Mirrors the command palette's
    /// actions so the two surfaces can never disagree about what a
    /// command does.
    pub(super) fn handle_menu_action(
        &mut self,
        action: crate::components::topbar::MenuAction,
        ctx: &egui::Context,
        window_w: f32,
    ) {
        use crate::components::topbar::MenuAction;
        match action {
            MenuAction::ImportFiles => self.request_import(crate::services::ImportKind::Files),
            MenuAction::ImportFolder => self.request_import(crate::services::ImportKind::Folder),
            MenuAction::AddStreamUrl => {
                self.app_state.active_nav = NavItem::Settings;
                self.refresh_view();
                self.dsp_state.settings_tab.active_category =
                    crate::components::settings_tab::SettingsCategory::Library;
                crate::components::settings_tab::request_settings_jump("Add a stream URL");
            }
            MenuAction::BackupLibrary => {
                if self.file_tasks.is_busy() {
                    self.toasts.info(tr!("Another file task is still running"));
                } else if !self.file_tasks.submit(FileTask::BackupLibrary) {
                    self.toasts
                        .warning(tr!("Could not start the background task"));
                }
            }
            MenuAction::Nav(item) => {
                self.app_state.active_nav = item;
                self.library_state.selected_album = None;
                self.library_state.selected_artist = None;
                self.library_state.selected_genre = None;
                self.library_state.selected_folder = None;
                self.refresh_view();
            }
            MenuAction::ToggleTheme => {
                self.theme.toggle();
                self.settings_dirty = true;
            }
            MenuAction::ToggleQueuePanel => {
                if window_w >= 1100.0 {
                    self.app_state.right_panel_visible = !self.app_state.right_panel_visible;
                } else {
                    self.app_state.right_overlay_open = !self.app_state.right_overlay_open;
                }
            }
            MenuAction::ToggleMiniPlayer => {
                let next = !self.app_state.mini_player;
                self.set_mini_player(next);
            }
            MenuAction::PlayPause => self.coordinator.toggle_play_pause(),
            MenuAction::Next => self.coordinator.next(),
            MenuAction::Previous => self.coordinator.previous(),
            MenuAction::Shuffle => {
                let new_shuffle = !self.coordinator.is_shuffle();
                self.coordinator.set_shuffle(new_shuffle);
                self.settings_dirty = true;
            }
            MenuAction::Repeat => {
                let next_mode = match self.coordinator.repeat_mode() {
                    domain::models::RepeatModeChoice::Off => domain::models::RepeatModeChoice::All,
                    domain::models::RepeatModeChoice::All => domain::models::RepeatModeChoice::One,
                    domain::models::RepeatModeChoice::One => domain::models::RepeatModeChoice::Off,
                };
                self.coordinator.set_repeat_mode(next_mode);
                self.settings_dirty = true;
            }
            MenuAction::Mute => {
                self.app_state.is_muted = !self.app_state.is_muted;
                let target_vol = if self.app_state.is_muted {
                    0.0
                } else {
                    self.app_state.volume
                };
                self.session.set_volume(target_vol);
                self.settings_dirty = true;
            }
            MenuAction::PureDirect => {
                self.toggle_bit_perfect();
                self.settings_dirty = true;
            }
            MenuAction::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Move the track-list cursor by `delta` rows (keyboard navigation).
    ///
    /// Without Shift the selection collapses to the new cursor row;
    /// with Shift it extends from the anchor the extension started at.
    /// Either way the cursor is `last_clicked_index`, so mouse and
    /// keyboard always agree on "the current row", and the table scrolls
    /// it into view on the next frame.
    pub(super) fn move_list_cursor(&mut self, delta: isize, extend: bool) {
        let len = self.library_state.displayed_tracks.len();
        if len == 0 {
            return;
        }
        let cur = self
            .library_state
            .last_clicked_index
            .unwrap_or(0)
            .min(len - 1);
        let next = (cur as isize + delta).clamp(0, len as isize - 1) as usize;
        self.jump_list_cursor_to(next, extend);
    }

    /// Jump the track-list cursor to an absolute row (Home/End).
    pub(super) fn jump_list_cursor(&mut self, index: usize, extend: bool) {
        let len = self.library_state.displayed_tracks.len();
        if len == 0 {
            return;
        }
        self.jump_list_cursor_to(index.min(len - 1), extend);
    }

    fn jump_list_cursor_to(&mut self, next: usize, extend: bool) {
        let state = &mut self.library_state;
        state.selected_track_ids.clear();
        if extend {
            let anchor = state
                .cursor_anchor
                .unwrap_or(next)
                .min(state.displayed_tracks.len() - 1);
            state.cursor_anchor = Some(anchor);
            let (lo, hi) = if anchor <= next {
                (anchor, next)
            } else {
                (next, anchor)
            };
            for track in &state.displayed_tracks[lo..=hi] {
                state.selected_track_ids.insert(track.id);
            }
        } else {
            state.cursor_anchor = Some(next);
            if let Some(track) = state.displayed_tracks.get(next) {
                state.selected_track_ids.insert(track.id);
            }
        }
        state.last_clicked_index = Some(next);
        state.cursor_needs_scroll = true;
    }

    /// Play the cursor row (Enter while the list has keyboard focus).
    pub(super) fn play_cursor_track(&mut self) {
        let Some(idx) = self.library_state.last_clicked_index else {
            return;
        };
        if let Some(track) = self.library_state.displayed_tracks.get(idx).cloned() {
            self.play_track(track, None);
        }
    }

    /// Park a library removal for the current selection (Delete key):
    /// the confirmation modal from Iteration 11 guards it like any
    /// other destructive action.
    pub(super) fn park_delete_selection(&mut self) {
        if self.library_state.selected_track_ids.is_empty() {
            return;
        }
        let ids: Vec<domain::ids::TrackId> = self
            .library_state
            .selected_track_ids
            .iter()
            .copied()
            .collect();
        self.app_state.pending_confirm = Some(crate::state::app_state::ConfirmRequest {
            title: "Remove from library".to_string(),
            message: format!(
                "Remove {} tracks from your library?\n\n\
                 This deletes their library entries, ratings, history, and \
                 playlist membership. The audio files themselves are not deleted.",
                ids.len()
            ),
            confirm_label: "Remove".to_string(),
            action: crate::state::app_state::ConfirmAction::DeleteTracks(ids),
        });
    }

    /// Select every track in the current (filtered) list (Ctrl+A).
    pub(super) fn select_all_displayed(&mut self) {
        self.library_state.selected_track_ids = self
            .library_state
            .displayed_tracks
            .iter()
            .map(|t| t.id)
            .collect();
    }

    /// The tracks a rating shortcut applies to: the multi-selection when one
    /// exists, otherwise the track that is playing.
    pub(super) fn rating_targets(&self) -> Vec<domain::ids::TrackId> {
        let selected: Vec<domain::ids::TrackId> = self
            .library_state
            .selected_tracks_in_order()
            .into_iter()
            .map(|t| t.id)
            .collect();
        if !selected.is_empty() {
            return selected;
        }
        self.coordinator
            .current_track()
            .map(|t| vec![t.id])
            .unwrap_or_default()
    }

    /// Set (or clear, with 0) the rating of the selection or the playing track.
    pub(super) fn rate_targets(&mut self, rating: u8) {
        let ids = self.rating_targets();
        if ids.is_empty() {
            return;
        }
        match self.track_repo.rate_many(&ids, rating) {
            Ok(()) => {
                for id in ids {
                    self.coordinator.update_track_rating(id, rating.min(5));
                }
                // Reload the view so a Rating sort or the Rating filter sees
                // the new value immediately.
                self.refresh_after_rating();
            }
            Err(e) => {
                log::warn!("Could not save the rating: {e}");
                self.toasts
                    .error(tr_args!("Could not save the rating: {error}", "error" => e));
            }
        }
    }

    /// Step the selection's rating up or down, clamping at 0 and 5.
    pub(super) fn step_target_rating(&mut self, delta: i8) {
        let ids = self.rating_targets();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            let current = self
                .library_state
                .all_tracks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.rating)
                .or_else(|| {
                    self.track_repo
                        .get_by_id(&id)
                        .ok()
                        .flatten()
                        .map(|t| t.rating)
                })
                .unwrap_or(0);
            let next = (current as i16 + delta as i16).clamp(0, 5) as u8;
            if next != current {
                match self.track_repo.set_rating(&id, next) {
                    Ok(()) => self.coordinator.update_track_rating(id, next),
                    Err(e) => {
                        log::warn!("Could not save the rating for {id}: {e}");
                        self.toasts
                            .error(tr_args!("Could not save the rating: {error}", "error" => e));
                    }
                }
            }
        }
        self.refresh_after_rating();
    }

    /// Refresh the library after a rating change.
    ///
    /// Ratings affect the visible sort, the Rating quick filter and saved
    /// smart playlists, and they are also part of the in-memory track model
    /// shown by the properties modal. Reloading from the database keeps all of
    /// those in step with the value that was just persisted.
    pub(super) fn refresh_after_rating(&mut self) {
        self.reload_library();
    }
    /// Apply the current track's own DSP profile, if it has one.
    ///
    /// A profile is a **diff** against the user's global chain, not a copy of
    /// it: the track names the parameters it changes and inherits the rest.
    /// The global chain is captured before the first profile takes over and
    /// put back the moment a track without one plays.
    pub(super) fn apply_track_dsp_profile(&mut self) {
        let Some(track) = self.coordinator.current_track().cloned() else {
            return;
        };
        if self.dsp_profile_track == Some(track.id) {
            return;
        }

        // The library view shows which preset this track points at, even when
        // a full profile outranks that pointer.
        self.refresh_track_preset_binding();

        let profile = match self.track_dsp_repo.get(&track.id) {
            Ok(Some(p)) if !p.is_neutral() => p,
            Ok(_) => {
                // No profile, or one that changes nothing: the track plays
                // with the user's own settings. Restoring them matters — the
                // previous track's profile is still applied otherwise.
                self.dsp_profile_track = Some(track.id);
                self.restore_global_chain();
                // The base a future override for this track is authored
                // against: the chain before the user starts adjusting it.
                self.dsp_track_base = Some(crate::state::ChainPreset::capture(
                    "Track base",
                    "",
                    &self.dsp_state.eq_panel,
                    &self.dsp_state.settings_tab,
                ));

                // A track may point at a shared library preset instead of
                // carrying a full profile. The pointer ranks below a profile
                // (handled above) and above the device binding.
                if let Ok(Some(record)) =
                    self.eq_presets_repo.preset_for_track(&track.id.to_string())
                {
                    match crate::state::StoredPreset::from_record(&record) {
                        Ok(preset) => {
                            // Snapshot the global chain before the preset
                            // changes it, so the next full-profile track does
                            // not mistake this curve for the global one.
                            if self.app_state.dsp_global_snapshot.is_none() {
                                self.app_state.dsp_global_snapshot =
                                    Some(crate::state::ChainPreset::capture(
                                        "Global",
                                        "",
                                        &self.dsp_state.eq_panel,
                                        &self.dsp_state.settings_tab,
                                    ));
                            }
                            preset.curve.apply(&mut self.dsp_state.eq_panel);
                            self.dsp_state.push_imported_eq(&self.session);
                        }
                        Err(e) => {
                            log::warn!(
                                "EQ preset {} bound to {} could not be decoded: {e}",
                                record.name,
                                track.title
                            );
                            self.toasts.warning(tr_args!(
                                "Could not apply the EQ preset bound to {title}: {error}",
                                "title" => &track.title,
                                "error" => e
                            ));
                        }
                    }
                }
                return;
            }
            Err(e) => {
                log::warn!("Could not read the DSP profile for {}: {e}", track.title);
                self.toasts.warning(tr_args!(
                    "Could not read the DSP profile for {title}: {error}",
                    "title" => &track.title,
                    "error" => e
                ));
                return;
            }
        };
        self.dsp_profile_track = Some(track.id);

        // Save the user's own chain before the first profile takes over, so
        // it can be put back when a track without one plays.
        if self.app_state.dsp_global_snapshot.is_none() {
            self.app_state.dsp_global_snapshot = Some(crate::state::ChainPreset::capture(
                "Global",
                "",
                &self.dsp_state.eq_panel,
                &self.dsp_state.settings_tab,
            ));
        }
        let global = self
            .app_state
            .dsp_global_snapshot
            .clone()
            .expect("the snapshot was just captured");

        let patch = match crate::state::chain_override::legacy_patch(&profile, &global) {
            Some(patch) => patch,
            // A profile that only carries ReplayGain has no chain diff; an
            // empty patch means "global chain plus the gain below".
            None if profile.replaygain_override_db.is_some() => serde_json::json!({}),
            None => {
                self.restore_global_chain();
                return;
            }
        };
        let Some(mut merged) = crate::state::chain_override::merge_chain(&global, &patch) else {
            log::warn!(
                "The DSP profile for {} does not fit the current chain; leaving the global chain",
                track.title
            );
            self.toasts.warning(tr_args!(
                "The DSP profile for {title} does not fit the current chain; playing with the global chain",
                "title" => &track.title
            ));
            self.restore_global_chain();
            return;
        };
        // Apply the track's own gain on top of the chain's preamp. The panels
        // therefore show the level actually reaching the engine, and the
        // global chain is restored untouched when the track ends.
        if let Some(gain_db) = profile.replaygain_override_db {
            merged.eq.add_track_gain(gain_db);
        }

        merged.apply(
            &mut self.dsp_state.eq_panel,
            &mut self.dsp_state.settings_tab,
        );
        self.dsp_state.sync_chain_to_session(&self.session);
        self.toasts.info(tr_args!(
            "Using this track's own chain for \u{201c}{title}\u{201d}",
            "title" => &track.title
        ));
    }

    /// Put the user's own chain back.
    ///
    /// The snapshot exists only while a track's own profile is applied, so
    /// this is a no-op when the user has never had a profile take over.
    pub(super) fn restore_global_chain(&mut self) {
        let Some(global) = self.app_state.dsp_global_snapshot.take() else {
            return;
        };
        global.apply(
            &mut self.dsp_state.eq_panel,
            &mut self.dsp_state.settings_tab,
        );
        self.dsp_state.sync_chain_to_session(&self.session);
    }

    /// Open the loudness inspector for the current track.
    ///
    /// The album's other tracks are captured here rather than per frame, so
    /// the inspector can show how the track sits inside its album without
    /// scanning the library on every redraw.
    pub(super) fn open_loudness_inspector(&mut self) {
        let Some(current) = self.coordinator.current_track().cloned() else {
            return;
        };
        let album = current.album.clone();
        let artist = current.artist.clone();
        self.app_state.loudness_modal.album_tracks = if album.is_empty() {
            Vec::new()
        } else {
            self.library_state
                .all_tracks
                .iter()
                .filter(|t| t.album == album && t.artist == artist)
                .cloned()
                .collect()
        };
        self.app_state.loudness_modal.is_open = true;
    }

    /// Open the per-track DSP editor for a track.
    pub(super) fn open_track_dsp(&mut self, track: &Track) {
        self.app_state.track_dsp_modal.track_id = Some(track.id);
        self.app_state.track_dsp_modal.is_open = true;
    }
    /// Open the import-from-other-players dialog.
    ///
    /// The playlists are found and matched against the library here, so the
    /// dialog does not walk the library on every frame it is open.
    pub(super) fn open_import_playlists(&mut self) {
        let found = library::find_playlists();
        let tracks = &self.library_state.all_tracks;
        let matched: Vec<usize> = found
            .iter()
            .map(|p| crate::modals::import_playlists_modal::match_count(p, tracks))
            .collect();
        let state = &mut self.app_state.import_playlists_modal;
        state.found = found;
        state.matched = matched;
        state.ticked = vec![true; state.found.len()];
        state.is_open = true;
    }

    /// Open the library statistics.
    ///
    /// The summary is computed here rather than per frame, so opening the
    /// view does not walk the whole library on every redraw.
    pub(super) fn open_library_stats(&mut self) {
        self.app_state.library_stats_modal.stats =
            crate::modals::library_stats_modal::LibraryStats::from_tracks(
                &self.library_state.all_tracks,
            );
        self.app_state.library_stats_modal.is_open = true;
    }

    /// Move the keyboard focus to the search field.
    ///
    /// The Settings and Help views have no search box, so the shortcut returns
    /// to the library first and focuses the field on the next frame.
    pub(super) fn request_search_focus(&mut self) {
        if matches!(self.app_state.active_nav, NavItem::Help | NavItem::Settings) {
            self.app_state.active_nav = NavItem::Home;
        }
        self.app_state.focus_search = true;
    }
    /// Switch between the normal library shell and the compact mini player.
    /// The viewport resize itself is applied in the frame loop so it can be
    /// undone cleanly when the user restores the normal window.
    /// Enter or leave the full-screen Now Playing mode.
    ///
    /// The window goes genuinely full screen: the mode is about looking at
    /// the music, and a large window inside a desktop is not that.
    pub(super) fn set_now_playing_full(&mut self, ctx: &egui::Context, enabled: bool) {
        if self.app_state.now_playing_full == enabled {
            return;
        }
        self.app_state.now_playing_full = enabled;
        // The two modes are exclusive: the mini player and the full-screen
        // view are both the whole window. Leaving the mini player means
        // putting the normal geometry back before going full screen.
        if enabled && self.app_state.mini_player {
            self.app_state.mini_player = false;
            self.mini_applied = false;
            let (w, h) = self.normal_window_size;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(
                1080.0, 640.0,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                w.max(1080.0),
                h.max(640.0),
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::Normal,
            ));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(enabled));
    }

    pub(super) fn set_mini_player(&mut self, enabled: bool) {
        self.app_state.mini_player = enabled;
    }

    /// Opens the native OS picker on a worker thread for files or a folder.
    pub fn request_import(&mut self, kind: ImportKind) {
        match kind {
            ImportKind::Files => self.import_service.request_files(),
            ImportKind::Folder => self.import_service.request_folder(),
            // SaveM3u is driven by `export_playlist_as_m3u`, and the organize
            // destination by the organizer, never from here.
            ImportKind::Playlist => self.import_service.request_playlist(),
            ImportKind::SaveM3u => {}
            ImportKind::OrganizeDestination => {}
            ImportKind::ClapLibrary => self.import_service.request_clap_library(),
        }
    }

    /// Evaluate ZoneSwitch routing rules for the current track and switch active zone if matched.
    pub(super) fn apply_track_zone_switch(&mut self) {
        let Some(track) = self.coordinator.current_track().cloned() else {
            return;
        };
        if self.zone_switch_track == Some(track.id) {
            return;
        }
        self.zone_switch_track = Some(track.id);

        if let Some(target_zone_id) = self.zone_coordinator.evaluate_zone_switch(&track) {
            if target_zone_id != self.zone_coordinator.active_zone_id() {
                self.zone_coordinator.set_active_zone(target_zone_id);
                if let Some(zone) = self.zone_coordinator.active_zone() {
                    self.session
                        .set_output_device(zone.config.output_device.clone());
                    self.session.set_volume(zone.effective_volume());
                }
            }
        }
    }

    /// Play a track, evaluating ZoneSwitch rules before dispatching to the playback coordinator.
    pub(super) fn play_track(
        &mut self,
        track: domain::models::Track,
        new_queue: Option<Vec<domain::models::Track>>,
    ) {
        if let Some(target_zone_id) = self.zone_coordinator.evaluate_zone_switch(&track) {
            if target_zone_id != self.zone_coordinator.active_zone_id() {
                self.zone_coordinator.set_active_zone(target_zone_id);
                if let Some(zone) = self.zone_coordinator.active_zone() {
                    self.session
                        .set_output_device(zone.config.output_device.clone());
                    self.session.set_volume(zone.effective_volume());
                }
            }
        }
        self.zone_switch_track = Some(track.id);
        self.coordinator.play_track(track, new_queue);
    }
}
