use super::*;

impl ShadowPlayerApp {
    pub fn load_persisted_settings(&mut self) {
        if let Ok(app_settings) = self.repos.settings.load() {
            // The language is decided before anything is rendered, so the
            // first frame is already in the right language. An empty
            // preference means "ask the environment"; the POSIX locale
            // variables decide, and English is the fallback.
            self.locale = app_settings.locale.clone();
            crate::i18n::init(&self.locale);
            self.theme = if app_settings.theme_dark {
                Theme::dark()
            } else {
                Theme::light()
            };
            let active_theme_pref = self
                .repos
                .settings
                .get_value("active_theme")
                .ok()
                .flatten()
                .filter(|s| !s.is_empty());

            if let Some(theme_name) = active_theme_pref {
                self.theme_manager.active_id = theme_name.clone();
                self.theme = self
                    .theme_manager
                    .resolve_theme(&theme_name, !app_settings.theme_dark);
            }
            self.app_state.playback.volume = app_settings.volume;
            self.app_state.playback.is_muted = app_settings.is_muted;
            self.app_state.library.current_sort = app_settings.sort_field;
            self.app_state.library.current_sort_order = app_settings.sort_order;
            self.app_state.library.is_grid_view =
                app_settings.view_mode == domain::models::ViewMode::Grid;
            self.library_state.collection_view = app_settings.collection_view;
            self.window_size = (
                app_settings
                    .window_width
                    .max(crate::layout::MIN_WINDOW_WIDTH),
                app_settings
                    .window_height
                    .max(crate::layout::MIN_WINDOW_HEIGHT),
            );
            self.coordinator.set_shuffle(app_settings.shuffle);
            self.coordinator.set_repeat_mode(app_settings.repeat_mode);
            self.dsp_state.settings_tab.bit_perfect = app_settings.bit_perfect_enabled;
            self.dsp_state.settings_tab.allow_multiple_instances =
                app_settings.allow_multiple_instances;
            self.multi_instance_allowed = app_settings.allow_multiple_instances;
            self.dsp_state.settings_tab.audio_profile = app_settings.audio_profile;
            if let Some(device) = &app_settings.selected_device {
                self.dsp_state.settings_tab.output_device = device.clone();
            }

            let eff_vol = if app_settings.is_muted {
                0.0
            } else {
                app_settings.volume
            };
            self.session.set_volume(eff_vol);

            // The interface scale lives in AppSettings, not the DSP blob: the
            // next launch has to apply it before the first frame. Project it
            // into the settings state the Appearance card edits. This stays
            // inside the `Ok(app_settings)` arm so a failed load cannot apply
            // a stale scale.
            self.dsp_state.settings_tab.ui_scale =
                crate::layout::clamp_ui_scale(app_settings.ui_scale);
        }

        // 1b. Song-table layout: column shares and row density. Stored as its
        // own JSON blob so adding a column in a later version does not make
        // older settings fail to deserialize.
        if let Ok(Some(json)) = self.repos.settings.get_value("song_table_prefs") {
            match serde_json::from_str::<crate::components::songs_table::SongTablePrefs>(&json) {
                Ok(prefs) => {
                    self.app_state.library.column_widths = prefs.widths;
                    self.app_state.library.rating_width = prefs.rating_width;
                    self.app_state.library.row_density = prefs.density;
                    let mut presets = if prefs.presets.is_empty() {
                        // Settings from a build before column presets have no
                        // preset list, but do have the user's Title/Artist/Album
                        // proportions. Carry those into the Default layout rather
                        // than silently snapping back to the factory widths.
                        let mut builtins = crate::components::songs_table::ColumnPreset::builtins();
                        builtins[0] =
                            crate::components::songs_table::ColumnPreset::from_legacy_widths(
                                prefs.widths,
                            );
                        builtins
                    } else {
                        prefs.presets
                    };
                    if presets.is_empty() {
                        presets = crate::components::songs_table::ColumnPreset::builtins();
                    }
                    for preset in &mut presets {
                        *preset = preset.clone().normalized();
                    }
                    self.app_state.library.active_column_preset =
                        prefs.active_preset.min(presets.len().saturating_sub(1));
                    self.app_state.library.column_presets = presets;
                }
                Err(e) => log::warn!("Could not read the saved song-table layout: {e}"),
            }
        }

        // 2. Persistent Eq Settings (EQ layout, bands, gains, preamp, tone controls, custom presets, window position)
        if let Ok(Some(json)) = self.repos.settings.get_value("eq_settings") {
            if let Ok(saved_eq) =
                serde_json::from_str::<crate::components::eq_panel::PersistentEqState>(&json)
            {
                saved_eq.apply_to(&mut self.dsp_state.eq_panel);
            }
        }

        // 3. Persistent Audio / DSP Settings (Speed, pitch, crossfade, spatial acoustics, dac config)
        if let Ok(Some(json)) = self.repos.settings.get_value("dsp_settings") {
            match serde_json::from_str::<crate::components::settings_tab::SettingsTabState>(&json) {
                Ok(saved) => {
                    // Presets and the live CLAP summary are skipped by serde:
                    // they keep their own storage key / are refreshed each
                    // frame.
                    let clap = std::mem::take(&mut self.dsp_state.settings_tab.clap);
                    // This preference lives in `AppSettings` because the next
                    // launch reads it before the database opens. The older
                    // `dsp_settings` blob also contains the field, and may be
                    // stale, so keep the value just loaded from AppSettings.
                    let allow_multiple = self.dsp_state.settings_tab.allow_multiple_instances;
                    self.dsp_state.settings_tab = saved;
                    self.dsp_state.settings_tab.clap = clap;
                    self.dsp_state.settings_tab.allow_multiple_instances = allow_multiple;
                    self.theme.reduce_motion = self.dsp_state.settings_tab.reduce_motion;
                }
                Err(e) => {
                    log::warn!("Could not read the saved audio settings, using defaults: {e}");
                }
            }
        }

        // The interface scale is projected inside the `Ok(app_settings)` arm
        // above, where the value is still in scope.

        // 4. Directories of individually imported song files (shown in Settings)
        if let Ok(Some(json)) = self.repos.settings.get_value("imported_file_dirs") {
            if let Ok(dirs) = serde_json::from_str::<Vec<PathBuf>>(&json) {
                self.app_state.imported_dirs = dirs;
            }
        }

        // 5. Whole-chain DSP presets. Stored separately from the live EQ/DSP
        // state: a preset outlives the settings it was captured from.
        if let Ok(Some(json)) = self.repos.settings.get_value("chain_presets") {
            match serde_json::from_str::<Vec<crate::state::ChainPreset>>(&json) {
                Ok(presets) => self.dsp_state.settings_tab.chain_presets = presets,
                Err(e) => log::warn!("Ignoring unreadable chain presets: {}", e),
            }
        }

        // 6. Batch-organizer preferences (last pattern and destination).
        if let Ok(Some(json)) = self.repos.settings.get_value("organize_prefs") {
            match serde_json::from_str::<crate::modals::OrganizePrefs>(&json) {
                Ok(prefs) => {
                    self.organize.pattern = prefs.pattern;
                    self.organize.destination = prefs.destination;
                }
                Err(e) => log::warn!("Ignoring unreadable organizer preferences: {e}"),
            }
        }

        // 7. CLAP plugin rack presets. The plugin itself is restored by the
        // engine (it owns the insert); what lives here is the named snapshots
        // the user saved, which the engine knows nothing about.
        if let Ok(Some(json)) = self.repos.settings.get_value("clap_rack") {
            match serde_json::from_str::<crate::state::clap_rack::ClapRackPrefs>(&json) {
                Ok(prefs) => {
                    self.dsp_state.clap_rack.presets = prefs.presets;
                    self.dsp_state.clap_rack.last_library = prefs.last_library;
                }
                Err(e) => log::warn!("Ignoring unreadable CLAP rack presets: {e}"),
            }
        }

        // 8. Speaker setup & acoustic alignment state
        if let Ok(Some(json)) = self.repos.settings.get_value("speaker_setup_state") {
            match serde_json::from_str::<crate::modals::SpeakerSetupModalState>(&json) {
                Ok(mut state) => {
                    state.apply_to_session(&self.session);
                    self.app_state.modals.speaker_setup_modal = state;
                }
                Err(e) => log::warn!("Ignoring unreadable speaker setup state: {e}"),
            }
        }

        // Sync restored state to audio session
        self.dsp_state.sync_all_to_session(&self.session);

        // The engine rebuilds the DSP graph on its first tick, so a plugin
        // restored from the persisted engine config only becomes visible after
        // that. Ask for the rack view for a few frames rather than once, so the
        // answer does not depend on which frame the graph happened to be built
        // in.
        self.clap_refresh_frames = CLAP_STARTUP_REFRESHES;
    }

    /// Change the interface language.
    ///
    /// An empty preference means "follow the environment", so the POSIX
    /// locale variables decide again. The change takes effect on the next
    /// frame, and is written to the settings with the next save.
    pub(super) fn set_locale(&mut self, preference: String) {
        self.locale = preference.clone();
        crate::i18n::init(&preference);
        self.settings_dirty = true;
        if let Some(ctx) = &self.watcher_hub.wake_ctx {
            ctx.request_repaint();
        }
    }

    /// Install the persisted interface scale, then keep egui's zoom and the
    /// setting in step.
    ///
    /// egui already handles Ctrl +/− and Ctrl+scroll; reading the resulting
    /// zoom back means those shortcuts persist too, instead of resetting on
    /// the next launch. `ui_scale_grace` covers the frame between
    /// `set_zoom_factor` and the pass where egui applies it.
    pub(super) fn apply_interface_scale(&mut self, ctx: &egui::Context) {
        if !self.ui_scale_applied {
            let scale = crate::layout::clamp_ui_scale(self.dsp_state.settings_tab.ui_scale);
            self.dsp_state.settings_tab.ui_scale = scale;
            ctx.set_zoom_factor(scale);
            self.ui_scale_applied = true;
            self.ui_scale_grace = 2;
            return;
        }

        if self.ui_scale_grace > 0 {
            self.ui_scale_grace -= 1;
            return;
        }

        let actual = ctx.zoom_factor();
        let target = self.dsp_state.settings_tab.ui_scale;
        if (actual - target).abs() > 0.001 {
            let clamped = crate::layout::clamp_ui_scale(actual);
            if (clamped - actual).abs() > 0.001 {
                ctx.set_zoom_factor(clamped);
                self.ui_scale_grace = 2;
            }
            self.dsp_state.settings_tab.ui_scale = clamped;
            self.settings_dirty = true;
        }
    }

    /// Change the interface scale from the Appearance card. The caller has
    /// already applied `ctx.set_zoom_factor`; this keeps the projection and
    /// the dirty flag in step.
    pub(super) fn set_interface_scale(&mut self, scale: f32) {
        let scale = crate::layout::clamp_ui_scale(scale);
        self.dsp_state.settings_tab.ui_scale = scale;
        self.settings_dirty = true;
        self.ui_scale_grace = 2;
    }

    pub fn save_persisted_settings(&self) -> bool {
        self.settings_writer.submit(self.settings_snapshot())
    }
    pub(super) fn settings_snapshot(&self) -> settings_writer::Snapshot {
        let (eq_persisted, dsp) = self.dsp_state.persisted_chain();
        // 1. Save AppSettings
        let app_settings = domain::models::AppSettings {
            theme_dark: !self.theme.is_light,
            volume: self.app_state.playback.volume,
            is_muted: self.app_state.playback.is_muted,
            sort_field: self.app_state.library.current_sort,
            sort_order: self.app_state.library.current_sort_order,
            view_mode: if self.app_state.library.is_grid_view {
                domain::models::ViewMode::Grid
            } else {
                domain::models::ViewMode::List
            },
            collection_view: self.library_state.collection_view,
            audio_profile: self.dsp_state.settings_tab.audio_profile,
            repeat_mode: self.coordinator.repeat_mode(),
            shuffle: self.coordinator.is_shuffle(),
            selected_device: if self.dsp_state.settings_tab.output_device.is_empty() {
                None
            } else {
                Some(self.dsp_state.settings_tab.output_device.clone())
            },
            bit_perfect_enabled: dsp.bit_perfect,
            allow_multiple_instances: self.multi_instance_allowed,
            // Read from the live window, not a fixed pair of numbers: the value
            // written here is what the next launch restores.
            window_width: if self.app_state.shell.mini_player {
                self.normal_window_size.0
            } else {
                self.window_size.0
            },
            window_height: if self.app_state.shell.mini_player {
                self.normal_window_size.1
            } else {
                self.window_size.1
            },
            ui_scale: self.dsp_state.settings_tab.ui_scale,
            locale: self.locale.clone(),
        };
        settings_writer::Snapshot {
            app: app_settings,
            eq: eq_persisted,
            dsp,
            dirs: self.app_state.imported_dirs.clone(),
            organize: crate::modals::OrganizePrefs {
                pattern: self.organize.pattern.clone(),
                destination: self.organize.destination.clone(),
            },
            rack: crate::state::clap_rack::ClapRackPrefs {
                presets: self.dsp_state.clap_rack.presets.clone(),
                last_library: self.dsp_state.clap_rack.last_library.clone(),
            },
            table: crate::components::songs_table::SongTablePrefs {
                widths: self.app_state.library.column_widths,
                density: self.app_state.library.row_density,
                rating_width: self.app_state.library.rating_width,
                presets: self.app_state.library.column_presets.clone(),
                active_preset: self.app_state.library.active_column_preset,
            },
            speakers: self.app_state.modals.speaker_setup_modal.clone(),
        }
    }
}

/// `true` while the eval harness is driving the UI: it must not write the real
/// settings file from a screenshot run. In a normal build this is a constant
/// `false` and the environment variable is never read.
pub(super) fn eval_holds_persistence() -> bool {
    #[cfg(feature = "eval-tools")]
    {
        std::env::var("SHADOWPLAYER_EVAL").is_ok()
    }
    #[cfg(not(feature = "eval-tools"))]
    {
        false
    }
}

impl ShadowPlayerApp {
    /// Event-driven settings persistence across sessions.
    ///
    /// Window size, theme and transport changes mark the state dirty; writing
    /// on every 120th frame made an otherwise idle app wake the disk twice a
    /// second.
    ///
    /// Skips the write while the eval harness is driving the UI, so a
    /// screenshot run never overwrites the real settings file.
    pub(super) fn persist_settings_if_dirty(&mut self, ctx: &egui::Context) {
        // Throttle disk writes: a dirty flag set on every frame (e.g. during a
        // volume-slider drag) must not produce dozens of full settings saves per
        // second. Flush at most once a second while dirty; the final flush
        // happens in `on_exit()`.
        if eval_holds_persistence() || !self.settings_dirty {
            return;
        }
        let remaining =
            std::time::Duration::from_secs(1).saturating_sub(self.settings_last_save.elapsed());
        if !remaining.is_zero() {
            ctx.request_repaint_after(remaining);
            return;
        }
        // Once queued the worker owns retries, even if the UI goes idle.
        self.settings_dirty = !self.save_persisted_settings();
        self.settings_last_save = std::time::Instant::now();
    }

    /// Recompute the effective theme from the active/staged theme and the
    /// user's motion preference.
    pub(in crate::app) fn sync_effective_theme(&mut self) {
        let base = self.theme_manager.effective_theme();
        let mut effective = base;
        effective.reduce_motion = self.dsp_state.settings_tab.reduce_motion;
        self.theme = effective;
        self.applied_theme = None;
    }
}
