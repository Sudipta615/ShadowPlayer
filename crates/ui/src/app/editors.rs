use super::*;

impl ShadowPlayerApp {
    pub(super) fn render_editor_modals(&mut self, ctx: &egui::Context) {
        // Smart playlist editor: rule-based, self-updating playlists. Re-evaluate
        // the draft only when it changed, so typing never re-queries the library
        // more than once per frame.
        if self.smart_playlist_editor.is_open && self.smart_playlist_editor.draft_dirty {
            let draft = self.smart_playlist_editor.draft.clone();
            self.library_state
                .evaluate_smart(&self.repos.smart_playlist, &draft);
            self.smart_playlist_editor.draft_dirty = false;
        }
        let sp_actions = show_smart_playlist_editor(
            ctx,
            &mut self.smart_playlist_editor,
            &self.library_state.smart_playlists,
            &self.library_state.smart_playlist_tracks,
            &self.theme,
        );
        let mut sp_changed = false;
        if let Some(sp) = sp_actions.save {
            match self.repos.smart_playlist.save(&sp) {
                Ok(saved) => {
                    self.app_state.shell.active_nav = NavItem::SmartPlaylist(saved.id);
                    self.smart_playlist_editor.is_new = false;
                    self.smart_playlist_editor.draft = saved;
                    sp_changed = true;
                }
                Err(e) => {
                    log::warn!("Could not save smart playlist: {}", e);
                    self.toasts.error(
                        tr_args!("Could not save the smart playlist: {error}", "error" => e),
                    );
                }
            }
        }
        if let Some(id) = sp_actions.delete {
            match self.repos.smart_playlist.delete(&id) {
                Ok(()) => {
                    if self.app_state.shell.active_nav == NavItem::SmartPlaylist(id) {
                        self.app_state.shell.active_nav = NavItem::Home;
                    }
                    if !self.smart_playlist_editor.is_new
                        && self.smart_playlist_editor.draft.id == id
                    {
                        self.smart_playlist_editor.is_open = false;
                    }
                    sp_changed = true;
                }
                Err(e) => {
                    log::warn!("Could not delete the smart playlist: {e}");
                    self.toasts.error(
                        tr_args!("Could not delete the smart playlist: {error}", "error" => e),
                    );
                }
            }
        }
        if let Some(id) = sp_actions.open {
            if let Some(sp) = self
                .library_state
                .smart_playlists
                .iter()
                .find(|s| s.id == id)
                .cloned()
            {
                self.smart_playlist_editor.open_existing(&sp);
            }
        }
        if sp_changed {
            // The definition changed, so every cached answer is out of date.
            self.library_state.request_smart_refresh();
            self.reload_library();
        }

        // Playlist manager: create / rename / delete / add songs.
        if self.app_state.modals.open_playlist_editor {
            self.app_state.modals.open_playlist_editor = false;
            self.app_state.modals.playlist_editor.open(None);
        }
        let pl_actions = show_playlist_editor(
            ctx,
            &mut self.app_state.modals.playlist_editor,
            &self.library_state.playlists,
            &self.library_state.all_tracks,
            &self.playlist_editor_tracks,
            &self.theme,
            &self.library_state.search_index,
        );
        let mut pl_changed = false;
        if let Some(name) = pl_actions.create {
            match self.repos.playlist.create(&name, None) {
                Ok(new_pl) => {
                    self.app_state.modals.playlist_editor.selected = Some(new_pl.id);
                    self.playlist_editor_tracks.clear();
                    pl_changed = true;
                }
                Err(e) => {
                    log::warn!("Could not create playlist: {}", e);
                    self.toasts
                        .error(tr_args!("Could not create the playlist: {error}", "error" => e));
                }
            }
        }
        if let Some((id, name)) = pl_actions.rename {
            match self.repos.playlist.rename(&id, &name) {
                Ok(()) => pl_changed = true,
                Err(e) => {
                    log::warn!("Could not rename the playlist: {e}");
                    self.toasts
                        .error(tr_args!("Could not rename the playlist: {error}", "error" => e));
                }
            }
        }
        if let Some(id) = pl_actions.delete {
            match self.repos.playlist.delete(&id) {
                Ok(()) => {
                    if self.app_state.modals.playlist_editor.selected == Some(id) {
                        self.app_state.modals.playlist_editor.selected = None;
                    }
                    self.playlist_editor_tracks.clear();
                    pl_changed = true;
                }
                Err(e) => {
                    log::warn!("Could not delete the playlist: {e}");
                    self.toasts
                        .error(tr_args!("Could not delete the playlist: {error}", "error" => e));
                }
            }
        }
        if let Some((pl, tr)) = pl_actions.add_track {
            match self.repos.playlist.add_track(&pl, &tr) {
                Ok(()) => pl_changed = true,
                Err(e) => {
                    log::warn!("Could not add the track to the playlist: {e}");
                    self.toasts.error(
                        tr_args!("Could not add the track to the playlist: {error}", "error" => e),
                    );
                }
            }
            self.playlist_editor_tracks = load_playlist_tracks(&self.repos.playlist, &pl);
        }
        if let Some((pl, linked)) = pl_actions.link_playlist {
            match self.repos.playlist.add_link(&pl, &linked) {
                Ok(()) => self.toasts.success(tr!(Msg::S087398277D809E0D)),
                Err(e) => self
                    .toasts
                    .warning(tr_args!("Could not link the playlist: {error}", "error" => e)),
            }
            self.playlist_editor_tracks = load_playlist_tracks(&self.repos.playlist, &pl);
            pl_changed = true;
        }
        if let Some((pl, tr)) = pl_actions.remove_track {
            match self.repos.playlist.remove_track(&pl, &tr) {
                Ok(()) => {
                    self.coordinator.playlist_track_removed(pl, tr);
                    pl_changed = true;
                }
                Err(e) => {
                    log::warn!("Could not remove the track from the playlist: {e}");
                    self.toasts
                        .error(tr_args!("Could not remove the track from the playlist: {error}", "error" => e));
                }
            }
            self.playlist_editor_tracks = load_playlist_tracks(&self.repos.playlist, &pl);
        }
        if let Some((pl, from, to)) = pl_actions.move_track {
            match self.repos.playlist.move_track(&pl, from, to) {
                Ok(()) => pl_changed = true,
                Err(e) => {
                    log::warn!("Could not reorder the playlist: {e}");
                    self.toasts
                        .error(tr_args!("Could not reorder the playlist: {error}", "error" => e));
                }
            }
            self.playlist_editor_tracks = load_playlist_tracks(&self.repos.playlist, &pl);
        }
        if let Some(id) = pl_actions.select_changed {
            self.playlist_editor_tracks = load_playlist_tracks(&self.repos.playlist, &id);
        }
        if let Some(format) = pl_actions.export {
            if let Some(id) = self.app_state.modals.playlist_editor.selected {
                let name = self
                    .library_state
                    .playlists
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "playlist".to_string());
                let tracks = self.playlist_editor_tracks.clone();
                self.export_playlist(name, tracks, format);
            }
        }
        if pl_changed {
            self.reload_library();
        }

        // Duplicate-track finder.
        let dupe_actions = show_duplicates_modal(ctx, &mut self.duplicates, &self.theme);
        if dupe_actions.rescan {
            self.scan_duplicates();
        }
        if dupe_actions.remove_selected {
            let ids: Vec<domain::ids::TrackId> = self.duplicates.selected.iter().copied().collect();
            if ids.is_empty() {
                self.toasts
                    .info(tr!("Select the duplicates to remove first"));
            } else if self.services.file_tasks.is_busy() {
                self.toasts.info(tr!("Another file task is still running"));
            } else {
                // Unlinking files and deleting their rows is disk work; the
                // worker reports what it managed, and the poll side refreshes.
                let delete_from_disk = self.duplicates.delete_from_disk;
                if !self.services.file_tasks.submit(FileTask::DeleteTracks {
                    ids,
                    delete_from_disk,
                }) {
                    self.toasts
                        .warning(tr!("Could not start the background task"));
                }
            }
        }

        // Batch organizer.
        let organize_actions = show_organize_modal(ctx, &mut self.organize, &self.theme);
        if organize_actions.reset_pattern {
            self.organize.reset_pattern();
        }
        if organize_actions.clear_destination {
            self.organize.set_destination(None);
        }
        if organize_actions.pick_destination {
            self.services.import.request_organize_destination();
        }
        if organize_actions.apply {
            self.apply_organize_plan();
        }

        // Edit Song Info dialog.
        let edit_actions =
            show_edit_track_modal(ctx, &mut self.app_state.modals.edit_track, &self.theme);
        if let Some(track) = edit_actions.save {
            if let Err(e) = self.repos.track.update_metadata(&track) {
                log::warn!("Could not save track metadata: {}", e);
                self.toasts
                    .error(tr_args!("Could not save the track info: {error}", "error" => e));
            }
            // The file is the source of truth: an edit that only lives in the
            // database is lost the moment the file moves or the library is
            // rebuilt from disk, so the tags are written back too.
            if edit_actions.write_to_file {
                let tags = audio_session::engine::decode::EditorialTags {
                    title: Some(track.title.clone()),
                    artist: Some(track.artist.clone()),
                    album: Some(track.album.clone()),
                    genre: track.genre.clone(),
                    year: track.year,
                    track_number: track.track_number,
                    disc_number: track.disc_number,
                };
                // Writing tags is a file write. It runs on the worker and
                // reports back, so a slow disk cannot stall this frame.
                if !self.services.file_tasks.submit(FileTask::WriteTags {
                    path: track.path.clone(),
                    tags,
                    success_message: Some(tr_args!(
                        "Updated the tags in {file}",
                        "file" => track
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| track.path.display().to_string())
                    )),
                }) {
                    self.toasts
                        .warning(tr!("Could not start the background task"));
                }
            }
            self.reload_library();
        }

        // The per-track DSP editor.
        {
            // The editor works on whichever track it was opened for, not
            // only the one that happens to be playing.
            let dsp_track = self
                .app_state
                .modals
                .track_dsp_modal
                .track_id
                .and_then(|id| {
                    self.library_state
                        .all_tracks
                        .iter()
                        .find(|t| t.id == id)
                        .cloned()
                })
                .or_else(|| self.coordinator.current_track().cloned());
            let is_current_track = dsp_track.as_ref().is_some_and(|track| {
                self.coordinator
                    .current_track()
                    .is_some_and(|current| current.id == track.id)
            });

            // The chain as the panels hold it, and the base a save is diffed
            // against. While a profile is applied the base is the user's
            // global chain; on an unprofiled track it is the chain as it was
            // when the track started, so adjustments made while auditioning
            // this track do not silently rewrite the global chain.
            let current_chain = crate::state::ChainPreset::capture(
                "Current",
                "",
                &self.dsp_state.eq_panel,
                &self.dsp_state.settings_tab,
            );
            let base_chain = self
                .app_state
                .dsp_global_snapshot
                .clone()
                .or_else(|| {
                    if is_current_track {
                        self.dsp_track_base.clone()
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| current_chain.clone());

            let dsp_actions = crate::modals::track_dsp_modal::show_track_dsp_modal(
                ctx,
                &mut self.app_state.modals.track_dsp_modal,
                &self.repos.track_dsp,
                dsp_track.as_ref(),
                crate::modals::track_dsp_modal::TrackDspContext {
                    current_chain: &current_chain,
                    base_chain: &base_chain,
                    is_current_track,
                },
                &self.theme,
            );
            if let Some(replaygain) = dsp_actions.replaygain_override {
                if let Some(track) = dsp_track.clone() {
                    let mut profile = self
                        .repos
                        .track_dsp
                        .get(&track.id)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    profile.replaygain_override_db = replaygain;
                    let result = if profile.is_neutral() {
                        self.repos.track_dsp.clear(&track.id)
                    } else {
                        self.repos.track_dsp.set(&track.id, &profile)
                    };
                    match result {
                        Ok(()) => {
                            if is_current_track {
                                self.dsp_profile_track = None;
                                self.apply_track_dsp_profile();
                            }
                            self.toasts.info(match replaygain {
                                Some(db) => tr_args!(
                                    "{title} now plays with a {db} dB ReplayGain override",
                                    "title" => &track.title,
                                    "db" => format!("{:+.1}", db)
                                ),
                                None => tr_args!("{title} uses the library gain again", "title" => &track.title),
                            });
                        }
                        Err(e) => self
                            .toasts
                            .warning(tr_args!("Could not save the ReplayGain override: {error}", "error" => e)),
                    }
                }
            }
            if dsp_actions.save_profile {
                if let Some(track) = dsp_track.clone() {
                    // A chain save must not discard the independently edited
                    // ReplayGain field, and the applied gain must not leak
                    // into the chain diff (it would then be applied twice).
                    let replaygain = self
                        .repos
                        .track_dsp
                        .get(&track.id)
                        .ok()
                        .flatten()
                        .and_then(|p| p.replaygain_override_db);
                    let mut chain_for_diff = current_chain.clone();
                    if let Some(gain_db) = replaygain {
                        chain_for_diff.eq.preamp_db -= gain_db;
                    }
                    let mut profile = crate::modals::track_dsp_modal::profile_from_chain(
                        &base_chain,
                        &chain_for_diff,
                    );
                    profile.replaygain_override_db = replaygain;
                    match self.repos.track_dsp.set(&track.id, &profile) {
                        Ok(()) => {
                            let count = profile
                                .overrides
                                .as_ref()
                                .map(|patch| {
                                    crate::state::chain_override::describe_overrides(patch).len()
                                })
                                .unwrap_or(0);
                            self.toasts.success(if count == 1 {
                                tr_args!(
                                    "Saved {count} chain parameter as {title}'s own override",
                                    "count" => count,
                                    "title" => &track.title
                                )
                            } else {
                                tr_args!(
                                    "Saved {count} chain parameters as {title}'s own override",
                                    "count" => count,
                                    "title" => &track.title
                                )
                            });
                            if is_current_track && self.app_state.dsp_global_snapshot.is_none() {
                                // The chain in the panels was authored for
                                // this track. Keep the chain it started with
                                // as the global, and let the profile apply on
                                // top of it from now on.
                                self.app_state.dsp_global_snapshot = Some(base_chain.clone());
                                self.dsp_profile_track = None;
                                self.dsp_track_base = None;
                                self.apply_track_dsp_profile();
                            }
                        }
                        Err(e) => self
                            .toasts
                            .warning(tr_args!("Could not save the profile: {error}", "error" => e)),
                    }
                }
            }
            if dsp_actions.clear_profile {
                if let Some(track) = dsp_track.clone() {
                    match self.repos.track_dsp.clear(&track.id) {
                        Ok(()) => {
                            self.toasts
                                .info(tr_args!("{title} uses the global settings again", "title" => &track.title));
                            if is_current_track {
                                self.dsp_profile_track = None;
                                self.restore_global_chain();
                                self.dsp_track_base = None;
                                self.apply_track_dsp_profile();
                            }
                        }
                        Err(e) => self.toasts.warning(
                            tr_args!("Could not remove the profile: {error}", "error" => e),
                        ),
                    }
                }
            }
        }
    }
}
