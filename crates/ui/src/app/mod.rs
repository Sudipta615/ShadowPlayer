use std::path::PathBuf;
use std::sync::Arc;

use audio_session::AudioSession;
use database::Database;
use domain::models::Track;
use eframe::egui::{self, Margin, Pos2, Rect, Sense, Vec2};
use playback::PlaybackCoordinator;

use crate::components::clap_rack_panel::show_clap_rack_panel;
use crate::components::command_palette::{PaletteAction, PaletteEntry};
use crate::components::mini_player::MiniPlayer;
use crate::components::sidebar::NavItem;
use crate::components::topbar::{render_action_button, TopbarAction};
use crate::layout::{render_right_drawer, render_sidebar};
use crate::modals::{
    show_artwork_fetch_modal, show_autoeq_modal, show_autotag_modal, show_bit_perfect_modal,
    show_duplicates_modal, show_edit_track_modal, show_eq_panel, show_media_tools_modal,
    show_organize_modal, show_playlist_editor, show_room_measurement_modal,
    show_smart_playlist_editor, show_speaker_setup_modal, show_track_properties_modal,
    ArtworkFetchModalState, AutotagModalState, DuplicatesState, MediaToolsTab, OrganizeState,
    RoomMeasurementState, SmartPlaylistEditorState,
};
use crate::services::{
    ControlService, FileTask, FileTaskEvent, ImportKind, ImportResult, LyricsService,
    MediaToolEvent, MprisCommand, MprisSnapshot, PresetIoEvent,
};
use crate::state::{
    AppState, DspState, LibraryState, RecommendationState, SleepTimerMode, TelemetryState,
};
use crate::theme::{Theme, ThemeFonts, ThemeManager};
use crate::views::{
    render_albums_view, render_artists_view, render_folders_view, render_genres_view,
    render_help_view, render_main_playback_view, render_settings_view, HelpState,
};

mod actions;
mod autotag;
mod clap_eval;
mod command_palette;
mod desktop;
mod editors;
mod eq_presets;
mod eval;
mod file_tasks;
mod history;
mod imports;
mod library_actions;
mod modals;
mod open_files;
mod profiles;
pub use profiles::commit_pending as apply_pending_profile;
mod recommendation_actions;
mod render;
mod repaint_policy;
mod repos;
mod service_poll;
mod services;
mod settings_io;
mod settings_writer;
mod shortcuts;
mod watcher_hub;

#[cfg(feature = "eval-tools")]
use clap_eval::ClapEval;
use library_actions::load_playlist_tracks;
use repos::Repos;
use services::Services;
use settings_io::eval_holds_persistence;
use watcher_hub::LibraryWatcherHub;
/// Authoritative orchestrator for ShadowPlayer desktop interface
pub struct ShadowPlayerApp {
    session: Arc<AudioSession>,
    coordinator: PlaybackCoordinator,

    /// Every database repository, one collaborator instead of fourteen fields.
    repos: Repos,
    /// The track whose DSP profile was last applied, so the profile is
    /// applied once per track rather than once per frame.
    dsp_profile_track: Option<domain::ids::TrackId>,
    /// The track whose ZoneSwitch routing was last evaluated.
    zone_switch_track: Option<domain::ids::TrackId>,
    /// The chain as it stood when the current track started with no profile.
    /// The user may adjust the chain while listening to author that track's
    /// override; this is the base the override is diffed against, so those
    /// adjustments do not silently become the global chain.
    dsp_track_base: Option<crate::state::ChainPreset>,
    pub zone_coordinator: playback::ZoneCoordinator,

    /// Every background service and worker, one collaborator.
    services: Services,
    /// Worker status, counters, and the playback edge tracker.
    recommendation_state: RecommendationState,
    /// Persistent data directory, used for non-database settings that must be
    /// readable before the database is opened.
    data_dir: PathBuf,
    /// Mirrors the Settings toggle; changes are written to the pre-launch
    /// marker immediately.
    multi_instance_allowed: bool,
    /// The saved language preference. Empty means "follow the environment".
    locale: String,

    app_state: AppState,
    library_state: LibraryState,
    dsp_state: DspState,
    help_state: HelpState,
    smart_playlist_editor: SmartPlaylistEditorState,
    theme: Theme,
    /// The theme variant currently installed in the egui context. `None` means
    /// no style has been applied yet; the app only rebuilds egui's style when
    /// this differs from `theme.is_light`.
    applied_theme: Option<Theme>,
    /// Typeface roles currently installed in the egui context. A change means
    /// egui's font atlas must be rebuilt before the next frame is drawn.
    applied_fonts: Option<ThemeFonts>,
    settings_dirty: bool,
    transfer: profiles::Transfer,
    settings_writer: settings_writer::SettingsWriter,
    opening: Option<open_files::Pending>,
    /// Last time settings were flushed to disk; used to throttle writes.
    settings_last_save: std::time::Instant,
    /// Whether the persisted interface scale has been installed in egui.
    /// The first frame must not treat egui's default zoom as a user change.
    ui_scale_applied: bool,
    /// Frames to skip before reading egui's zoom back. `set_zoom_factor`
    /// applies at the next pass, so an immediate read would look like a user
    /// change and overwrite the saved value with the old one.
    ui_scale_grace: u8,

    pub theme_manager: ThemeManager,
    pub autotag_modal: AutotagModalState,
    pub artwork_fetch_modal: ArtworkFetchModalState,
    /// Room-correction measurement wizard.
    pub room_measurement: RoomMeasurementState,
    pub media_tools: crate::modals::MediaToolsModalState,

    /// Tracks belonging to the playlist currently selected in the manager.
    playlist_editor_tracks: Vec<domain::models::Track>,
    /// Previous frame's current-track id, used by the end-of-track sleep timer.
    prev_track_id: Option<domain::ids::TrackId>,
    /// Whether playback was running on the previous frame (sleep-timer edge detection).
    prev_playing: bool,

    /// Filesystem watching, debounce, and the pending scan queue.
    watcher_hub: LibraryWatcherHub,
    /// Playlist staged for export, written once the save dialog returns.
    pending_playlist_export: Option<(String, Vec<library::M3uEntry>, library::PlaylistFormat)>,
    /// Duplicate-track finder state.
    duplicates: DuplicatesState,
    /// Batch organize / rename state.
    organize: OrganizeState,
    /// Frames left in which to ask the engine for the CLAP rack view at
    /// startup. A plugin restored from the engine's own config only becomes
    /// visible once the graph has been rebuilt, which happens on the engine's
    /// first ticks; asking for a few frames means the answer does not depend on
    /// which frame that was.
    clap_refresh_frames: u32,
    /// `SHADOWPLAYER_EVAL_CLAP`'s script, when that hook is in use.
    #[cfg(feature = "eval-tools")]
    clap_eval: Option<ClapEval>,
    /// Transient user-facing notifications.
    toasts: crate::components::toasts::ToastState,
    /// Last observed window size in logical points. Written every frame and
    /// persisted, so the next launch opens where the user left it instead of
    /// at the hard-coded default.
    window_size: (f32, f32),
    /// Size to restore when leaving the mini player. Mini mode never persists
    /// its 320x110 geometry as the normal window size.
    normal_window_size: (f32, f32),
    /// Whether the viewport commands for mini mode have been sent.
    mini_applied: bool,
    /// Cached `file://` artwork URI for the last track published to MPRIS/control,
    /// avoiding a filesystem `stat()` and URI percent-encoding every frame.
    mpris_art_cache: Option<(domain::ids::TrackId, Option<String>)>,
    /// Deduplication key for `MprisSnapshot` publication.
    mpris_last_key: Option<MprisPublishKey>,
    /// Whether the egui context has been attached to MPRIS/control services.
    desktop_ctx_attached: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MprisPublishKey {
    track_id: Option<domain::ids::TrackId>,
    playing: bool,
    volume_milli: u32,
    pos_quarter_secs: u32,
    repeat_mode: u8,
    shuffle: bool,
    rate_hundredths: u16,
}

/// How many frames the app keeps asking for the CLAP rack view after startup.
const CLAP_STARTUP_REFRESHES: u32 = 5;

impl ShadowPlayerApp {
    pub fn new(
        _cc: &eframe::CreationContext<'_>,
        session: Arc<AudioSession>,
        db: Database,
        control_service: Option<ControlService>,
        data_dir: PathBuf,
    ) -> Self {
        egui_extras::install_image_loaders(&_cc.egui_ctx);
        crate::theme::install_fonts(&_cc.egui_ctx);

        let repos = Repos::new(&db);
        let stored_zones = repos.zone.list_zones().unwrap_or_default();
        let stored_rules = repos.zone.list_rules().unwrap_or_default();
        let zone_coordinator = if stored_zones.is_empty() {
            playback::ZoneCoordinator::new(domain::zone::ZoneConfig::main_default())
        } else {
            playback::ZoneCoordinator::from_stored(stored_zones, stored_rules)
        };
        let coordinator = PlaybackCoordinator::new(session.clone(), db.clone());

        let services = Services::new(&db, &_cc.egui_ctx, control_service);
        let recommendation_state = RecommendationState::default();
        let watcher_hub = LibraryWatcherHub::new(Some(_cc.egui_ctx.clone()));

        let mut theme_manager = ThemeManager::new(&data_dir);
        let _ = theme_manager.write_example_theme();
        theme_manager.write_bundled_themes();
        theme_manager.load_all();

        let autotag_modal = AutotagModalState::default();
        let artwork_fetch_modal = ArtworkFetchModalState::default();

        let mut app = Self {
            session,
            coordinator,

            repos,
            dsp_profile_track: None,
            zone_switch_track: None,
            dsp_track_base: None,
            zone_coordinator,

            services,
            recommendation_state,
            data_dir,
            multi_instance_allowed: false,
            locale: String::new(),

            app_state: AppState::default(),
            library_state: LibraryState::default(),
            dsp_state: DspState::default(),
            help_state: HelpState::default(),
            smart_playlist_editor: SmartPlaylistEditorState::default(),
            theme: Theme::default(),
            applied_theme: None,
            applied_fonts: None,
            settings_dirty: false,
            transfer: profiles::Transfer::default(),
            opening: None,
            settings_writer: settings_writer::SettingsWriter::new(db.clone()),
            settings_last_save: std::time::Instant::now(),
            ui_scale_applied: false,
            ui_scale_grace: 0,

            theme_manager,
            autotag_modal,
            artwork_fetch_modal,
            room_measurement: RoomMeasurementState::default(),
            media_tools: crate::modals::MediaToolsModalState::default(),

            playlist_editor_tracks: Vec::new(),
            prev_track_id: None,
            prev_playing: false,

            watcher_hub,
            pending_playlist_export: None,
            duplicates: DuplicatesState::default(),
            organize: OrganizeState::default(),
            clap_refresh_frames: 0,
            #[cfg(feature = "eval-tools")]
            clap_eval: None,
            toasts: crate::components::toasts::ToastState::default(),
            window_size: (1280.0, 800.0),
            normal_window_size: (1280.0, 800.0),
            mini_applied: false,
            mpris_art_cache: None,
            mpris_last_key: None,
            desktop_ctx_attached: false,
        };

        // Load all persistent settings (normal, theme, EQ, DSP)
        if let Err(e) = app.activate_profile() {
            app.toasts.error(e.to_string());
        }
        app.load_persisted_settings();
        app.services
            .recommendation
            .set_batch_size(app.dsp_state.settings_tab.recommendation_batch_size);
        app.services.recommendation.refresh_stats();
        // Durable presets live in their own table, not in the settings JSON.
        app.reload_eq_presets();
        app.services.crossfade_preview.set_preview(
            app.dsp_state.settings_tab.crossfade_curve,
            app.dsp_state.settings_tab.crossfade_duration_secs,
        );

        app.reload_library();

        // Keep the library fresh: rebuild watchers for the saved roots and run a
        // catch-up scan so files added while the app was closed are picked up.
        app.rebuild_watchers();
        app.schedule_startup_scan();

        app
    }
}

impl eframe::App for ShadowPlayerApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_interface_scale(&ctx);
        self.prepare_frame(&ctx, frame);
        let is_playing = self.poll_services(&ctx);
        self.eval_hook(&ctx);
        self.poll_open_files();
        self.handle_dropped_files(&ctx);
        // 6. Global Keyboard Shortcuts
        self.handle_global_shortcuts(&ctx);

        // When the window is minimized nothing is visible on screen, so skip
        // telemetry/artwork/widget layout until restored. Service polling and
        // reactive transport updates above have already run.
        if !eval_holds_persistence() && ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.persist_settings_if_dirty(&ctx);
            return;
        }

        // 7. Polled Authoritative Telemetry
        let current_track = self.coordinator.current_track().cloned();
        let dur_secs = if self.session.duration_secs() > 0.0 {
            self.session.duration_secs() as f64
        } else if let Some(ref t) = current_track {
            t.duration_secs as f64
        } else {
            0.0
        };

        let telemetry = TelemetryState {
            position_secs: self.session.position_secs_compensated() as f64,
            duration_secs: dur_secs,
            is_playing,
            bit_perfect: self.session.bit_perfect(),
            bit_perfect_cause: self.session.bit_perfect_cause().map(|c| format!("{:?}", c)),
            spectrum: audio_session::engine::dsp::AnalyzerSnapshot::default(),
            meters: None,
        };

        // Cache lyrics for the current track. Artwork for visible rows is loaded
        // lazily by the views themselves, so no bulk preloading happens here.
        if let Some(ref t) = current_track {
            self.services.lyrics.ensure_loaded(t);
            self.services.artwork.ensure_loaded(&ctx, t);
        }

        let (active_lyrics, plain_lyrics) = current_track
            .as_ref()
            .map(|t| self.services.lyrics.get_lyrics_shared(&t.id))
            .unwrap_or_else(|| (std::sync::Arc::from([]), None));
        // The user's sync offset belongs to one track: reset it when the
        // track changes, then shift the lookup position by it (positive
        // offset = lines show later = compare against an earlier playhead).
        let current_id = current_track.as_ref().map(|t| t.id);
        let editor = &mut self.app_state.lyrics_editor;
        if editor.offset_track_id != current_id {
            editor.offset_track_id = current_id;
            editor.offset_secs = 0.0;
        }
        let lyric_offset = editor.offset_secs;
        let active_lyric_idx = LyricsService::active_index(
            &active_lyrics,
            telemetry.position_secs as f32 - lyric_offset,
        );
        let lyrics_source = current_track
            .as_ref()
            .and_then(|t| self.services.lyrics.source(&t.id));

        #[cfg(feature = "eval-tools")]
        let current_track = if std::env::var_os("SHADOWPLAYER_EVAL").is_some()
            && std::env::var_os("SHADOWPLAYER_EVAL_SELECTED").is_some()
        {
            self.library_state.displayed_tracks.first().cloned()
        } else {
            current_track
        };
        let playback = render::PlaybackView {
            current_track: current_track.as_ref(),
            telemetry: &telemetry,
            is_playing,
            active_lyrics: &active_lyrics,
            plain_lyrics: plain_lyrics.as_deref(),
            lyrics_source,
            active_lyric_idx,
        };

        #[cfg(target_os = "linux")]
        render::title_bar::show(ui, &self.theme);

        if self.render_now_playing_full(ui, &ctx, &playback) {
            self.render_bypass_warning(&ctx);
            self.persist_settings_if_dirty(&ctx);
            return;
        }
        if self.render_mini_player(ui, &playback) {
            self.render_bypass_warning(&ctx);
            self.persist_settings_if_dirty(&ctx);
            return;
        }

        let window_w = ctx.content_rect().width();
        self.render_main_layout(ui, &ctx, window_w, &playback);

        self.render_modals(&ctx, playback.current_track);
        self.render_bypass_warning(&ctx);
        self.persist_settings_if_dirty(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // eframe's storage callback is optional. Always snapshot the final edit.
        if !eval_holds_persistence() {
            self.save_persisted_settings();
        }
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if !eval_holds_persistence() {
            self.save_persisted_settings();
        }
    }
}
