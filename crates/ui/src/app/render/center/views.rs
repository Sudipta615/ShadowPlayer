//! The view switcher: dispatch from the active nav item to its view.

use super::super::PlaybackView;
use super::super::*;

impl ShadowPlayerApp {
    pub(super) fn render_view_switcher(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        playback: &PlaybackView<'_>,
    ) {
        // View Switcher
        let collection_view_before = self.library_state.collection_view;
        match self.app_state.shell.active_nav {
            NavItem::Albums => {
                let open_folders = render_albums_view(
                    ui,
                    &mut self.library_state,
                    &mut self.coordinator,
                    &mut self.services.artwork,
                    playback.current_track,
                    playback.is_playing,
                    &self.theme,
                    &self.repos.album,
                    &self.repos.favorites,
                );
                if open_folders {
                    self.app_state.shell.active_nav = NavItem::Folders;
                }
            }
            NavItem::Artists => {
                let open_folders = render_artists_view(
                    ui,
                    &mut self.library_state,
                    &mut self.coordinator,
                    &mut self.services.artwork,
                    playback.current_track,
                    playback.is_playing,
                    &self.theme,
                    &self.repos.artist,
                    &self.repos.favorites,
                );
                if open_folders {
                    self.app_state.shell.active_nav = NavItem::Folders;
                }
            }
            NavItem::Genres => {
                let open_folders = render_genres_view(
                    ui,
                    &mut self.library_state,
                    &mut self.coordinator,
                    &mut self.services.artwork,
                    playback.current_track,
                    playback.is_playing,
                    &self.theme,
                    &self.repos.genre,
                    &self.repos.favorites,
                );
                if open_folders {
                    self.app_state.shell.active_nav = NavItem::Folders;
                }
            }
            NavItem::Folders => {
                let mut scan_to_start = None;
                let mut import_req = None;
                let import_active = self.services.import.is_active();
                let show_stats = render_folders_view(
                    ui,
                    &mut self.library_state,
                    &mut self.services.scanner,
                    &mut self.coordinator,
                    &mut self.services.artwork,
                    playback.current_track,
                    &self.theme,
                    &self.repos.scan_roots,
                    &self.repos.track,
                    &self.repos.favorites,
                    import_active,
                    |path| scan_to_start = Some(path),
                    |kind| import_req = Some(kind),
                );
                if let Some(path) = scan_to_start {
                    self.start_scan(path);
                }
                if let Some(kind) = import_req {
                    self.request_import(kind);
                }
                if show_stats {
                    self.open_library_stats();
                }
            }
            NavItem::Settings => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(self.theme.space_sm);
                    self.profile_controls(ui);
                    if ui.button(tr!("Audio diagnostics")).clicked() {
                        self.app_state.modals.bit_perfect_modal_open = true;
                    }
                });
                let prev_light = self.theme.is_light;
                let mut scan_to_start = None;
                let mut import_req = None;
                let is_scanning = self.services.scanner.is_scanning();
                let import_active = self.services.import.is_active();
                let sv_actions = render_settings_view(
                    ui,
                    &mut self.dsp_state,
                    &self.session,
                    &mut self.theme,
                    &self.theme_manager,
                    &self.repos.scan_roots,
                    &self.repos.track,
                    is_scanning,
                    import_active,
                    &self.app_state.imported_dirs,
                    self.services.loudness.progress(),
                    &self.locale,
                    crate::components::settings_tab::CrossfadePreviewContext {
                        playing: self.services.crossfade_preview.is_playing(),
                        peaks: self.services.crossfade_preview.peaks(),
                        progress: self.services.crossfade_preview.progress(),
                        error: self.services.crossfade_preview.error(),
                    },
                    self.services.media_tools.is_busy(),
                    self.media_tools.export_progress.clone(),
                    self.services.media_tools.activity(),
                    crate::views::RecommendationSettingsContext {
                        analyzed: self.recommendation_state.analyzed,
                        total: self.recommendation_state.total,
                        feedback: self.recommendation_state.feedback_count,
                        analysis_running: self.recommendation_state.analysis_running,
                        analysis_done: self.recommendation_state.analysis_done,
                        analysis_total: self.recommendation_state.analysis_total,
                        analysis_failed: self.recommendation_state.analysis_failed,
                        analysis_current: &self.recommendation_state.analysis_current,
                    },
                    |path| scan_to_start = Some(path),
                    |kind| import_req = Some(kind),
                );
                self.handle_recommendation_settings(&sv_actions);
                if self.theme.is_light != prev_light {
                    self.settings_dirty = true;
                }
                // Settings view can mutate settings_tab directly on user input
                if ctx.input(|i| !i.raw.events.is_empty()) {
                    self.settings_dirty = true;
                }
                let allow_multiple = self.dsp_state.settings_tab.allow_multiple_instances;
                if allow_multiple != self.multi_instance_allowed {
                    self.multi_instance_allowed = allow_multiple;
                    if let Err(e) =
                        crate::services::set_multi_instance_enabled(&self.data_dir, allow_multiple)
                    {
                        log::warn!("Could not update the multi-instance marker: {e}");
                        self.toasts
                            .warning(tr_args!("Could not save the multi-instance preference: {error}", "error" => e));
                    }
                }
                if let Some(path) = scan_to_start {
                    self.start_scan(path);
                }
                if let Some(kind) = import_req {
                    self.request_import(kind);
                }
                if sv_actions.toggle_crossfade_preview {
                    let curve = self.dsp_state.settings_tab.crossfade_curve;
                    let duration = self.dsp_state.settings_tab.crossfade_duration_secs;
                    self.services.crossfade_preview.toggle(curve, duration);
                }
                if sv_actions.crossfade_config_changed {
                    let curve = self.dsp_state.settings_tab.crossfade_curve;
                    let duration = self.dsp_state.settings_tab.crossfade_duration_secs;
                    if self.services.crossfade_preview.is_playing() {
                        self.services.crossfade_preview.start(curve, duration);
                    } else {
                        self.services.crossfade_preview.set_preview(curve, duration);
                    }
                }
                if sv_actions.start_loudness_scan {
                    let write_tags = self.dsp_state.settings_tab.loudness_write_tags;
                    self.services.loudness.start(write_tags);
                }
                if sv_actions.cancel_loudness_scan {
                    self.services.loudness.cancel();
                }
                if sv_actions.find_duplicates {
                    self.scan_duplicates();
                }
                if let Some((name, url)) = sv_actions.add_stream_url.clone() {
                    self.add_stream_track(&url, &name);
                }
                if sv_actions.backup_library {
                    if self.services.file_tasks.is_busy() {
                        self.toasts.info(tr!("Another file task is still running"));
                    } else if !self.services.file_tasks.submit(FileTask::BackupLibrary) {
                        self.toasts
                            .warning(tr!("Could not start the background task"));
                    }
                }
                if sv_actions.restore_library {
                    if self.services.file_tasks.is_busy() {
                        self.toasts.info(tr!("Another file task is still running"));
                    } else if !self.services.file_tasks.submit(FileTask::PickRestoreBackup) {
                        self.toasts
                            .warning(tr!("Could not start the background task"));
                    }
                }
                if let Some(locale) = sv_actions.locale_changed {
                    self.set_locale(locale);
                }
                if let Some(preview_id) = sv_actions.preview_theme {
                    self.theme_manager.stage_theme(&preview_id);
                    self.sync_effective_theme();
                }
                if let Some(apply_id) = sv_actions.apply_theme {
                    self.theme_manager.stage_theme(&apply_id);
                    if let Some(committed) = self.theme_manager.commit_staged() {
                        let _ = self.repos.settings.set_value("active_theme", &committed);
                    }
                    self.sync_effective_theme();
                    self.settings_dirty = true;
                    self.toasts.success(tr!("Theme applied"));
                }
                if sv_actions.cancel_theme_preview {
                    self.theme_manager.unstage_theme();
                    self.sync_effective_theme();
                }
                if sv_actions.reload_themes {
                    self.theme_manager.load_all();
                    self.sync_effective_theme();
                    self.toasts.info(tr!("Themes reloaded"));
                }
                if sv_actions.reduce_motion_changed.is_some() {
                    self.sync_effective_theme();
                    self.settings_dirty = true;
                }
                if let Some(scale) = sv_actions.ui_scale_changed {
                    ctx.set_zoom_factor(crate::layout::clamp_ui_scale(scale));
                    self.set_interface_scale(scale);
                }
                if sv_actions.import_theme {
                    if let Some(paths) = rfd::FileDialog::new()
                        .set_title("Import ShadowPlayer Theme")
                        .add_filter(
                            "ShadowPlayer Theme (*.stm, *.shadowtheme, *.json)",
                            &["stm", "shadowtheme", "json"],
                        )
                        .pick_files()
                    {
                        let mut imported_count = 0;
                        let mut last_theme_id = None;
                        for path in paths {
                            match self.theme_manager.import_theme_from_path(&path) {
                                Ok(theme_id) => {
                                    imported_count += 1;
                                    last_theme_id = Some(theme_id);
                                }
                                Err(err) => {
                                    self.toasts.warning(tr_args!(
                                        "Failed to import {path}: {error}",
                                        "path" => path.display(),
                                        "error" => err
                                    ));
                                }
                            }
                        }
                        if let Some(theme_id) = last_theme_id {
                            self.theme_manager.stage_theme(&theme_id);
                            if let Some(committed) = self.theme_manager.commit_staged() {
                                let _ = self.repos.settings.set_value("active_theme", &committed);
                            }
                            self.sync_effective_theme();
                            self.settings_dirty = true;
                            self.toasts.success(tr_args!(
                                "Imported {count} theme(s) into custom-theme/",
                                "count" => imported_count
                            ));
                        }
                    }
                }
                if sv_actions.open_artwork_fetch {
                    let missing_count = self
                        .library_state
                        .all_tracks
                        .iter()
                        .filter(|t| !self.services.artwork.has_artwork(&t.id, &t.path))
                        .count();
                    self.artwork_fetch_modal.open(missing_count);
                }
                if sv_actions.open_room_measurement {
                    self.room_measurement.open();
                }
                if sv_actions.open_speaker_setup {
                    self.app_state.modals.speaker_setup_modal.open();
                }
                if sv_actions.open_cd_ripper {
                    self.media_tools.open(MediaToolsTab::Cd);
                }
                if sv_actions.open_transcode_export {
                    self.media_tools.open(MediaToolsTab::Export);
                }
                if sv_actions.open_update_check {
                    self.media_tools.update_enabled =
                        self.dsp_state.settings_tab.update_check_enabled;
                    self.media_tools.open(MediaToolsTab::Update);
                }
                if sv_actions.pick_converter_dir {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select Destination Folder")
                        .pick_folder()
                    {
                        self.dsp_state.settings_tab.converter_output_dir = folder;
                        self.settings_dirty = true;
                    }
                }
                if sv_actions.pick_converter_files {
                    if let Some(files) = rfd::FileDialog::new()
                        .set_title("Select Audio Files to Convert")
                        .add_filter(
                            "Audio Files",
                            &[
                                "flac", "wav", "mp3", "m4a", "aac", "ogg", "opus", "aiff", "alac",
                                "wv", "dsf", "dff", "caf",
                            ],
                        )
                        .pick_files()
                    {
                        for file in files {
                            if !self
                                .dsp_state
                                .settings_tab
                                .converter_input_files
                                .contains(&file)
                            {
                                self.dsp_state.settings_tab.converter_input_files.push(file);
                            }
                        }
                    }
                }
                if sv_actions.clear_converter_queue {
                    self.dsp_state.settings_tab.converter_input_files.clear();
                }
                if sv_actions.start_file_conversion {
                    if self.dsp_state.settings_tab.converter_input_files.is_empty() {
                        self.toasts
                            .warning("Add audio files to the queue before converting");
                    } else if self
                        .dsp_state
                        .settings_tab
                        .converter_output_dir
                        .as_os_str()
                        .is_empty()
                    {
                        self.toasts
                            .warning("Select a destination folder before converting");
                    } else {
                        let options = media_tools::transcode::TranscodeOptions {
                            format: self.dsp_state.settings_tab.converter_format,
                            sample_rate: if self.dsp_state.settings_tab.converter_sample_rate > 0 {
                                Some(self.dsp_state.settings_tab.converter_sample_rate)
                            } else {
                                None
                            },
                            channels: if self.dsp_state.settings_tab.converter_channels > 0 {
                                Some(self.dsp_state.settings_tab.converter_channels as usize)
                            } else {
                                None
                            },
                            copy_tags: self.dsp_state.settings_tab.converter_copy_tags,
                            overwrite: self.dsp_state.settings_tab.converter_overwrite,
                        };
                        let inputs = self.dsp_state.settings_tab.converter_input_files.clone();
                        let output_dir = self.dsp_state.settings_tab.converter_output_dir.clone();
                        let pattern = self
                            .dsp_state
                            .settings_tab
                            .converter_naming_pattern
                            .trim()
                            .to_string();
                        let naming_pattern = if pattern.is_empty() {
                            None
                        } else {
                            Some(pattern)
                        };
                        let overwrite = self.dsp_state.settings_tab.converter_overwrite;
                        self.dsp_state.settings_tab.converter_status_message =
                            Some("Converting files…".to_string());
                        let started = self.services.media_tools.transcode_batch_with_options(
                            inputs,
                            output_dir,
                            options,
                            naming_pattern,
                            overwrite,
                        );
                        if started {
                            self.toasts.info(tr!("Batch conversion started"));
                        }
                    }
                }
                if sv_actions.cancel_file_conversion {
                    self.services.media_tools.cancel();
                    self.dsp_state.settings_tab.converter_status_message =
                        Some("Conversion cancelled".to_string());
                    self.toasts.info(tr!("Conversion cancelled"));
                }
            }
            NavItem::Help => {
                render_help_view(
                    ui,
                    &mut self.help_state,
                    &self.theme,
                    &mut self.app_state,
                    &mut self.dsp_state,
                );
            }
            _ => {
                let mut view_action = render_main_playback_view(
                    ui,
                    &mut self.app_state,
                    &mut self.library_state,
                    &mut self.coordinator,
                    &mut self.services.artwork,
                    playback.current_track,
                    playback.is_playing,
                    &self.theme,
                    &self.repos.track,
                    &self.repos.playlist,
                    &self.repos.favorites,
                    self.dsp_state.settings_tab.recommendation_enabled,
                    self.recommendation_state.loading,
                    self.services.scanner.is_scanning(),
                );
                if view_action.start_recommendations {
                    self.start_recommendation_feed();
                }
                if view_action.start_recommendation_analysis {
                    self.start_recommendation_analysis();
                }
                for feedback in view_action.recommendation_feedback {
                    self.record_recommendation_feedback(feedback);
                }
                if let Some(q) = view_action.search_query.take() {
                    self.app_state.library.search_query = q;
                    self.refresh_view();
                }
                if let Some(nav) = view_action.switch_nav {
                    self.app_state.shell.active_nav = nav;
                    self.library_state.selected_album = None;
                    self.library_state.selected_artist = None;
                    self.library_state.selected_genre = None;
                    self.library_state.selected_folder = None;
                    self.refresh_view();
                }
                if view_action.create_playlist {
                    self.app_state.modals.open_playlist_editor = true;
                }
                if view_action.open_eq_panel {
                    self.dsp_state.eq_panel.is_open = !self.dsp_state.eq_panel.is_open;
                    self.settings_dirty = true;
                }
                if view_action.settings_dirty {
                    self.settings_dirty = true;
                }
                if view_action.open_loudness {
                    self.open_loudness_inspector();
                }
                if view_action.needs_reload {
                    self.refresh_view();
                }
                if view_action.removed_track {
                    self.reload_library();
                }
                if let Some(sp_id) = view_action.edit_smart_playlist {
                    if let Some(sp) = self
                        .library_state
                        .smart_playlists
                        .iter()
                        .find(|s| s.id == sp_id)
                        .cloned()
                    {
                        self.smart_playlist_editor.open_existing(&sp);
                    }
                }
                if view_action.refresh_smart_playlist {
                    self.refresh_smart_playlists();
                }
                if let Some(tracks) = view_action.organize_tracks {
                    self.open_organize(tracks, "Selection".to_string());
                }
                if let Some(tracks) = view_action.autotag_tracks {
                    let pairs: Vec<(domain::ids::TrackId, PathBuf)> =
                        tracks.iter().map(|t| (t.id, t.path.clone())).collect();
                    self.services.autotag.enqueue(pairs, false);
                    self.autotag_modal
                        .open_progress(self.services.autotag.progress().clone());
                }
                if let Some(tracks) = view_action.fetch_artwork_tracks {
                    let missing_count = tracks
                        .iter()
                        .filter(|t| !self.services.artwork.has_artwork(&t.id, &t.path))
                        .count();
                    self.artwork_fetch_modal.open(missing_count);
                    self.services
                        .artwork_fetch
                        .start(tracks, self.services.artwork.manager());
                }
            }
        }
        // The detail-page list/grid choice is its own persisted
        // preference, independent of the main Songs table.
        if self.library_state.collection_view != collection_view_before {
            self.settings_dirty = true;
        }
    }
}
