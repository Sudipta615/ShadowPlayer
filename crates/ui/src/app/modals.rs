use super::*;

impl ShadowPlayerApp {
    pub(super) fn render_bypass_warning(&mut self, ctx: &egui::Context) {
        if !self.dsp_state.awaiting_bypass() {
            return;
        }
        let mut decision = None;
        let closed = crate::dialog::show_modal(
            ctx,
            "bypass_volume",
            &tr!("Pure Direct"),
            390.0,
            &self.theme,
            |ui| {
                ui.label(tr!("Bypass disables software volume and may play at full level. Lower your hardware volume before continuing."));
                ui.horizontal(|ui| {
                    if ui.button(tr!("Cancel")).clicked() {
                        decision = Some(false);
                    }
                    if ui.button(tr!("Continue")).clicked() {
                        decision = Some(true);
                    }
                });
            },
        );
        if decision.is_some() || closed {
            let accepted = decision.unwrap_or(false);
            self.dsp_state.resolve_bypass(&self.session, accepted);
            self.settings_dirty |= accepted;
        }
    }

    /// Render the parked destructive-action confirmation, if any.
    ///
    /// Escape, the backdrop, the close button, and Cancel all mean
    /// "keep everything"; only the destructive button executes. The
    /// request is taken out of the state for the frame and put back
    /// only when the dialog is still open with no decision.
    pub(super) fn render_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(req) = self.app_state.modals.pending_confirm.take() else {
            return;
        };
        let mut confirmed = false;
        let mut cancelled = false;
        let theme = &self.theme;
        let closed =
            crate::dialog::show_modal(ctx, "confirm_destructive", &req.title, 380.0, theme, |ui| {
                ui.set_max_width(340.0);
                ui.label(
                    egui::RichText::new(&req.message)
                        .font(crate::theme::font(13.5))
                        .color(theme.text_secondary),
                );
                ui.add_space(theme.space_xl);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_resp = ui.button(
                        egui::RichText::new(&req.confirm_label)
                            .font(crate::theme::font(13.5))
                            .color(theme.destructive),
                    );
                    confirm_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            req.confirm_label.clone(),
                        )
                    });
                    if confirm_resp.clicked() {
                        confirmed = true;
                    }
                    ui.add_space(theme.space_sm);
                    if ui
                        .button(egui::RichText::new(tr!("Cancel")).font(crate::theme::font(13.5)))
                        .clicked()
                    {
                        cancelled = true;
                    }
                });
            });
        if confirmed {
            self.execute_confirm(req.action);
        } else if !cancelled && !closed {
            // Still open, no decision yet: park it back for the next frame.
            self.app_state.modals.pending_confirm = Some(req);
        }
    }

    /// Execute a confirmed destructive action, reporting the outcome.
    /// Failures are toasts (never log-only), and navigation/selection
    /// state only moves when the delete actually happened.
    fn execute_confirm(&mut self, action: crate::state::app_state::ConfirmAction) {
        use crate::state::app_state::ConfirmAction;
        match action {
            ConfirmAction::DeleteTracks(ids) => {
                let total = ids.len();
                let mut removed_ids = Vec::new();
                let mut first_err: Option<String> = None;
                for id in &ids {
                    match self.repos.track.remove_from_library(id) {
                        Ok(()) => removed_ids.push(*id),
                        Err(e) => {
                            log::warn!("Could not remove track {id} from the library: {e}");
                            if first_err.is_none() {
                                first_err = Some(e.to_string());
                            }
                        }
                    }
                }
                self.coordinator.remove_tracks(&removed_ids);
                let removed = removed_ids.len();
                self.library_state.clear_selection();
                match first_err {
                    Some(e) => self.toasts.error(tr_args!(
                        "Removed {removed} of {total} tracks; first failure: {error}",
                        "removed" => removed,
                        "total" => total,
                        "error" => e
                    )),
                    None => self.toasts.success(if removed == 1 {
                        tr_args!(
                            "Removed {removed} track from the library",
                            "removed" => removed
                        )
                    } else {
                        tr_args!(
                            "Removed {removed} tracks from the library",
                            "removed" => removed
                        )
                    }),
                }
                self.reload_library();
            }
            ConfirmAction::DeletePlaylist(id) => match self.repos.playlist.delete(&id) {
                Ok(()) => {
                    if self.app_state.shell.active_nav == NavItem::Playlist(id) {
                        self.app_state.shell.active_nav = NavItem::Home;
                    }
                    self.reload_library();
                    self.toasts.success(tr!("Playlist deleted"));
                }
                Err(e) => {
                    log::warn!("Could not delete playlist: {e}");
                    self.toasts
                        .error(tr_args!("Could not delete the playlist: {error}", "error" => e));
                }
            },
            ConfirmAction::DeleteSmartPlaylist(id) => match self.repos.smart_playlist.delete(&id) {
                Ok(()) => {
                    if self.app_state.shell.active_nav == NavItem::SmartPlaylist(id) {
                        self.app_state.shell.active_nav = NavItem::Home;
                    }
                    self.reload_library();
                    self.toasts.success(tr!("Smart playlist deleted"));
                }
                Err(e) => {
                    log::warn!("Could not delete smart playlist: {e}");
                    self.toasts.error(
                        tr_args!("Could not delete the smart playlist: {error}", "error" => e),
                    );
                }
            },
            ConfirmAction::ClearQueue => {
                self.coordinator.clear_queue();
                self.toasts.info(tr!("Queue cleared"));
            }
            ConfirmAction::RestoreStaged(src) => {
                if self.services.file_tasks.is_busy() {
                    self.toasts.info(tr!("Another file task is still running"));
                } else if !self.services.file_tasks.submit(FileTask::StageRestore(src)) {
                    self.toasts
                        .warning(tr!("Could not start the background task"));
                }
            }
        }
    }

    pub(super) fn render_modals(&mut self, ctx: &egui::Context, current_track: Option<&Track>) {
        // 10. Modals Execution
        // Destructive confirmations render first and above all: they guard
        // an action the user already chose, and nothing else should stack
        // on top of the decision.
        self.render_confirm_dialog(ctx);
        self.render_dsp_and_tool_modals(ctx, current_track);
        self.render_editor_modals(ctx);
        self.render_history_modals(ctx);
        self.render_library_modals(ctx);
        self.render_autotag_modals(ctx);
        self.render_command_palette(ctx);
    }

    pub(super) fn render_dsp_and_tool_modals(
        &mut self,
        ctx: &egui::Context,
        current_track: Option<&Track>,
    ) {
        // The applied headroom is a real level change on the whole mix, so the
        // studio shows it next to the preamp. One scalar from the lock-free
        // settings snapshot: no clone, no allocation, safe per frame.
        self.dsp_state.eq_panel.engine_headroom_db = self.session.eq_headroom_db();
        let mut eq_actions = show_eq_panel(ctx, &mut self.dsp_state.eq_panel, &self.theme);
        self.settings_dirty |= eq_actions.load_correction_ir
            || eq_actions.correction_enabled_changed.is_some()
            || eq_actions.correction_depth_changed.is_some();
        let want_import = eq_actions.import_curve;
        let want_export = eq_actions.export_curve;
        let preset_save = eq_actions.preset_save.take();
        let preset_apply = eq_actions.preset_apply.take();
        let preset_delete = eq_actions.preset_delete.take();
        let preset_default = eq_actions.preset_default.take();
        let preset_bind = eq_actions.preset_bind.take();
        let preset_bind_track = eq_actions.preset_bind_track.take();
        let preset_unbind_track = eq_actions.preset_unbind_track;
        let want_speaker_setup = eq_actions.open_speaker_setup;
        self.dsp_state
            .handle_eq_panel_actions(&self.session, eq_actions);
        if want_speaker_setup {
            self.app_state.modals.speaker_setup_modal.open();
        }
        if want_import {
            self.services.preset_io.request_import();
        }
        if want_export {
            let (name, text) = self.dsp_state.eq_panel.export_curve_text();
            self.services.preset_io.request_export(name, text);
        }
        if let Some(request) = preset_save {
            self.save_eq_preset(request);
        }
        if let Some(id) = preset_apply {
            self.apply_eq_preset(&id);
        }
        if let Some(id) = preset_delete {
            self.delete_eq_preset(&id);
        }
        if let Some(id) = preset_default {
            self.set_default_eq_preset(&id);
        }
        if let Some(request) = preset_bind {
            self.bind_eq_preset(request);
        }
        if let Some(id) = preset_bind_track {
            self.bind_eq_preset_to_track(&id);
        }
        if preset_unbind_track {
            self.unbind_eq_preset_from_track();
        }
        if self.dsp_state.eq_panel.is_open {
            self.settings_dirty = true;
        }

        // The plugin rack. The view is a snapshot the engine publishes, so the
        // window never touches the audio thread.
        let clap_view = self.session.clap_view();
        let clap_actions =
            show_clap_rack_panel(ctx, &mut self.dsp_state.clap_rack, &clap_view, &self.theme);
        if clap_actions.choose_library {
            self.request_import(ImportKind::ClapLibrary);
        }
        self.dsp_state
            .handle_clap_rack_actions(&self.session, clap_actions);
        if self.dsp_state.clap_rack.is_open {
            self.settings_dirty = true;
        }

        // The room-correction measurement wizard. The engine plays the sweep
        // and publishes progress; the modal only renders the state the app
        // already drained from the coordinator.
        let measurement_actions =
            show_room_measurement_modal(ctx, &mut self.room_measurement, &self.theme);
        if measurement_actions.start {
            self.room_measurement.mark_started();
            self.coordinator.measure_room(
                self.room_measurement.seconds,
                self.room_measurement.pre_emphasis,
                self.room_measurement.requested_device(),
            );
        }
        if measurement_actions.cancel {
            self.room_measurement.stage = "Cancelling measurement…".to_string();
            self.coordinator.cancel_room_measurement();
        }
        if measurement_actions.restart {
            self.room_measurement.phase =
                crate::modals::room_measurement_modal::MeasurementPhase::Setup;
            self.room_measurement.stage.clear();
            self.room_measurement.result = None;
            self.room_measurement.error = None;
            self.room_measurement.needs_devices = true;
        }
        if measurement_actions.close {
            self.room_measurement.close();
        }
        if measurement_actions.save_ir {
            if let Some(result) = self.room_measurement.result.as_ref() {
                let source = result.path.clone();
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Save Measurement WAV")
                    .set_file_name("room-measurement.wav")
                    .add_filter("WAV audio", &["wav"])
                    .save_file()
                {
                    // The copy is a file write; the worker reports the result.
                    let success_message = tr_args!(
                        "Measurement saved to {path}",
                        "path" => dest.display().to_string()
                    );
                    if !self.services.file_tasks.submit(FileTask::CopyFile {
                        source,
                        destination: dest,
                        success_message,
                    }) {
                        self.toasts
                            .warning(tr!("Could not start the background task"));
                    }
                }
            }
        }
        if measurement_actions.load_ir {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Load Impulse Response")
                .add_filter("WAV impulse response", &["wav"])
                .pick_file()
            {
                let eq = &mut self.dsp_state.eq_panel;
                eq.correction_ir_path = path.to_string_lossy().into_owned();
                eq.correction_draft = None;
                eq.correction_enabled = true;
                self.session
                    .restore_correction(&eq.correction_ir_path, true);
                self.settings_dirty = true;
                self.room_measurement.close();
                self.toasts
                    .info(tr_args!("Loading correction from {path}", "path" => path.display()));
            }
        }

        // The Tools workshop: CD extraction, transcode export and updates.
        let tool_actions = show_media_tools_modal(ctx, &mut self.media_tools, &self.theme);
        if tool_actions.close {
            self.media_tools.is_open = false;
        }
        if tool_actions.cancel {
            self.services.media_tools.cancel();
        }
        if tool_actions.pick_cd_output {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Choose a folder for ripped tracks")
                .pick_folder()
            {
                self.media_tools.cd_output_dir = dir;
            }
        }
        if tool_actions.pick_export_files {
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Choose audio files to export")
                .add_filter(
                    "Audio",
                    &[
                        "flac", "wav", "aif", "aiff", "mp3", "m4a", "aac", "ogg", "opus", "dsf",
                        "dff",
                    ],
                )
                .pick_files()
            {
                for file in files {
                    if !self.media_tools.export_inputs.contains(&file) {
                        self.media_tools.export_inputs.push(file);
                    }
                }
            }
        }
        if tool_actions.pick_export_output {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Choose an export folder")
                .pick_folder()
            {
                self.media_tools.export_output_dir = dir;
            }
        }
        if tool_actions.clear_export_files {
            self.media_tools.export_inputs.clear();
            self.media_tools.export_message = None;
            self.media_tools.export_error = None;
        }
        if tool_actions.probe_disc {
            self.media_tools.cd_error = None;
            self.media_tools.cd_progress = None;
            self.services.media_tools.probe_disc(
                self.media_tools.cd_device.clone(),
                self.media_tools.cd_fetch_metadata,
            );
        }
        if tool_actions.rip_disc {
            self.media_tools.cd_error = None;
            self.media_tools.cd_progress = None;
            self.services.media_tools.rip_disc(
                self.media_tools.cd_device.clone(),
                self.media_tools.cd_output_dir.clone(),
                self.media_tools.cd_format,
                self.media_tools.selected_tracks(),
                self.media_tools.cd_fetch_metadata,
            );
        }
        if tool_actions.start_export {
            self.media_tools.export_error = None;
            self.media_tools.export_progress = None;
            self.services.media_tools.transcode_files(
                self.media_tools.export_inputs.clone(),
                self.media_tools.export_output_dir.clone(),
                self.media_tools.update_format(),
                self.media_tools.export_copy_tags,
                self.media_tools.export_overwrite,
            );
        }
        if tool_actions.pick_update_dir {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Choose a folder for downloaded updates")
                .pick_folder()
            {
                self.media_tools.update_dir = dir;
            }
        }
        if let Some(enabled) = tool_actions.update_enabled_changed {
            self.dsp_state.settings_tab.update_check_enabled = enabled;
            self.settings_dirty = true;
        }
        if tool_actions.install_update || tool_actions.download_update || tool_actions.check_update
        {
            self.media_tools.update_message = None;
        }
        if tool_actions.install_update {
            if let Some(check) = self.media_tools.update_check.clone() {
                self.media_tools.update_error = None;
                self.media_tools.update_download = None;
                self.services
                    .media_tools
                    .install_update(self.media_tools.update_enabled, check);
            }
        }
        if tool_actions.check_update {
            self.media_tools.update_error = None;
            self.media_tools.update_check = None;
            self.media_tools.update_download = None;
            self.services.media_tools.check_for_update(
                self.media_tools.update_enabled,
                env!("CARGO_PKG_VERSION").to_string(),
            );
        }
        if tool_actions.download_update {
            if let Some(check) = self.media_tools.update_check.clone() {
                if let Some(asset) = check.recommended_asset.clone() {
                    self.media_tools.update_error = None;
                    self.media_tools.update_download = None;
                    self.services.media_tools.download_update(
                        self.media_tools.update_enabled,
                        check.release,
                        asset,
                        self.media_tools.update_dir.clone(),
                        false,
                    );
                }
            }
        }
        if tool_actions.open_release_page {
            if let Some(check) = &self.media_tools.update_check {
                ctx.open_url(egui::OpenUrl::new_tab(check.release.page_url.clone()));
            }
        }

        // The AutoEQ suggestion matches against a display name, not the
        // backend id stored in settings. Resolve through the device list
        // (`id`/`name`/`is_default`) so the name shown is the name matched,
        // falling back to the default device when the user has not pinned one.
        if self.dsp_state.autoeq.is_open {
            // The device list is normally populated by the settings page.
            // Opening AutoEQ directly must still resolve the connected
            // headphone, so make sure the cache exists before matching.
            self.dsp_state.refresh_output_devices(&self.session, false);
            self.dsp_state.autoeq.active_device_name = self.dsp_state.resolve_autoeq_device_name();
        }

        if let Some(curve) = show_autoeq_modal(ctx, &mut self.dsp_state.autoeq, &self.theme) {
            self.dsp_state.eq_panel.apply_imported_curve(&curve);
            self.dsp_state.push_imported_eq(&self.session);
            self.settings_dirty = true;
        }

        show_bit_perfect_modal(
            ctx,
            &mut self.app_state.modals.bit_perfect_modal_open,
            current_track,
            &self.session,
            &mut self.dsp_state,
            &self.theme,
        );

        show_speaker_setup_modal(
            ctx,
            &mut self.app_state.modals.speaker_setup_modal,
            &self.session,
            &self.theme,
        );
        if self.app_state.modals.speaker_setup_modal.is_open {
            self.settings_dirty = true;
        }

        let available_devices = if self.app_state.modals.zone_manager_modal.is_open {
            let needs_refresh = !self.app_state.modals.zone_manager_modal.was_open
                || self
                    .app_state
                    .modals
                    .zone_manager_modal
                    .devices_cached_at
                    .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(5));
            if needs_refresh {
                self.app_state.modals.zone_manager_modal.cached_devices =
                    self.session.available_devices();
                self.app_state.modals.zone_manager_modal.devices_cached_at =
                    Some(std::time::Instant::now());
            }
            std::mem::take(&mut self.app_state.modals.zone_manager_modal.cached_devices)
        } else {
            Vec::new()
        };
        let zone_actions = crate::modals::show_zone_manager_modal(
            ctx,
            &mut self.app_state.modals.zone_manager_modal,
            &self.zone_coordinator,
            &available_devices,
            &self.theme,
        );
        if self.app_state.modals.zone_manager_modal.is_open {
            self.app_state.modals.zone_manager_modal.cached_devices = available_devices;
        }
        for action in zone_actions {
            self.handle_zone_action(action);
        }

        show_track_properties_modal(
            ctx,
            self.app_state.modals.track_properties_track.as_ref(),
            &mut self.app_state.modals.track_properties_open,
            &self.theme,
        );
    }

    fn handle_zone_action(&mut self, action: crate::modals::ZoneManagerAction) {
        use crate::modals::ZoneManagerAction;
        match action {
            ZoneManagerAction::SetActiveZone(id) => {
                self.zone_coordinator.set_active_zone(id);
                if let Some(zone) = self.zone_coordinator.active_zone() {
                    self.session
                        .set_output_device(zone.config.output_device.clone());
                    self.session.set_volume(zone.effective_volume());
                }
            }
            ZoneManagerAction::CreateZone { name, device } => {
                let mut cfg = domain::zone::ZoneConfig::new_custom(name, device);
                cfg.created_at_unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let _ = self.repos.zone.save_zone(&cfg);
                self.zone_coordinator.add_zone(cfg);
            }
            ZoneManagerAction::DeleteZone(id) => {
                let _ = self.repos.zone.delete_zone(id);
                self.zone_coordinator.remove_zone(id);
            }
            ZoneManagerAction::SetOutputDevice { zone_id, device } => {
                if let Some(zone) = self.zone_coordinator.get_zone_mut(zone_id) {
                    zone.config.output_device = device.clone();
                    let _ = self.repos.zone.save_zone(&zone.config);
                }
                if self.zone_coordinator.active_zone_id() == zone_id {
                    self.session.set_output_device(device);
                }
            }
            ZoneManagerAction::SetVolume { zone_id, volume } => {
                if let Some(zone) = self.zone_coordinator.get_zone_mut(zone_id) {
                    zone.set_volume(volume);
                    let _ = self.repos.zone.save_zone(&zone.config);
                }
                if self.zone_coordinator.active_zone_id() == zone_id {
                    self.session.set_volume(volume);
                }
            }
            ZoneManagerAction::SetMuted { zone_id, muted } => {
                if let Some(zone) = self.zone_coordinator.get_zone_mut(zone_id) {
                    zone.set_muted(muted);
                    let _ = self.repos.zone.save_zone(&zone.config);
                }
                if self.zone_coordinator.active_zone_id() == zone_id {
                    let vol = if muted {
                        0.0
                    } else if let Some(zone) = self.zone_coordinator.active_zone() {
                        zone.config.volume
                    } else {
                        1.0
                    };
                    self.session.set_volume(vol);
                }
            }
            ZoneManagerAction::LinkZone {
                master,
                slave,
                offset_ms,
            } => {
                self.zone_coordinator.link_zones(master, slave, offset_ms);
                if let Some(slave_zone) = self.zone_coordinator.get_zone(slave) {
                    let _ = self.repos.zone.save_zone(&slave_zone.config);
                }
            }
            ZoneManagerAction::UnlinkZone(slave) => {
                self.zone_coordinator.unlink_zone(slave);
                if let Some(slave_zone) = self.zone_coordinator.get_zone(slave) {
                    let _ = self.repos.zone.save_zone(&slave_zone.config);
                }
            }
            ZoneManagerAction::SetTimingOffset { zone_id, offset_ms } => {
                if let Some(zone) = self.zone_coordinator.get_zone_mut(zone_id) {
                    zone.config.set_timing_offset(offset_ms);
                    let _ = self.repos.zone.save_zone(&zone.config);
                }
            }
            ZoneManagerAction::SetClockDrift { zone_id, drift_pct } => {
                if let Some(zone) = self.zone_coordinator.get_zone_mut(zone_id) {
                    zone.config.set_clock_drift(drift_pct);
                    let _ = self.repos.zone.save_zone(&zone.config);
                }
            }
            ZoneManagerAction::SaveRule(rule) => {
                let _ = self.repos.zone.save_rule(&rule);
                let rules = self.repos.zone.list_rules().unwrap_or_default();
                self.zone_coordinator.set_rules(rules);
            }
            ZoneManagerAction::DeleteRule(id) => {
                let _ = self.repos.zone.delete_rule(&id);
                let rules = self.repos.zone.list_rules().unwrap_or_default();
                self.zone_coordinator.set_rules(rules);
            }
            ZoneManagerAction::ToggleRule { rule_id, enabled } => {
                if let Ok(mut rules) = self.repos.zone.list_rules() {
                    if let Some(r) = rules.iter_mut().find(|r| r.id == rule_id) {
                        r.enabled = enabled;
                        let _ = self.repos.zone.save_rule(r);
                    }
                    self.zone_coordinator.set_rules(rules);
                }
            }
        }
    }

    pub(super) fn render_library_modals(&mut self, ctx: &egui::Context) {
        // The library statistics.
        crate::modals::library_stats_modal::show_library_stats_modal(
            ctx,
            &mut self.app_state.modals.library_stats_modal,
            &self.theme,
        );

        // The loudness inspector.
        crate::modals::loudness_modal::show_loudness_modal(
            ctx,
            &mut self.app_state.modals.loudness_modal,
            self.coordinator.current_track(),
            &self.theme,
        );
    }
}
