use std::path::PathBuf;
use std::sync::Arc;

use audio_session::AudioSession;
use database::{
    AlbumRepo, ArtistRepo, Database, EqPresetsRepo, FavoritesRepo, GenreRepo, HistoryRepo,
    PlaylistRepo, ScanRootsRepo, SettingsRepo, SmartPlaylistRepo, TrackRepo,
};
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
    ArtworkFetchModalState, AutotagModalState, DuplicateGroup, DuplicatesState, MediaToolsTab,
    OrganizeState, RoomMeasurementState, SmartPlaylistEditorState,
};
use crate::services::{
    ArtworkFetchService, ArtworkService, AutoEqCatalogService, AutotagService, ControlService,
    CrossfadePreview, FileTask, FileTaskEvent, FileTaskService, ImportKind, ImportResult,
    ImportService, LoudnessService, LyricsService, MediaToolEvent, MediaToolsService, MprisCommand,
    MprisService, MprisSnapshot, PresetIoEvent, PresetIoService, RecommendationAnalysisService,
    RecommendationService, ScannerService, WaveformService,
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
mod recommendation_actions;
mod render;
mod repaint_policy;
mod service_poll;
mod settings_io;
mod shortcuts;

#[cfg(feature = "eval-tools")]
use clap_eval::ClapEval;
use library_actions::load_playlist_tracks;
use settings_io::eval_holds_persistence;
/// Authoritative orchestrator for ShadowPlayer desktop interface
pub struct ShadowPlayerApp {
    session: Arc<AudioSession>,
    coordinator: PlaybackCoordinator,

    track_repo: TrackRepo,
    track_dsp_repo: database::TrackDspRepo,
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
    playlist_repo: PlaylistRepo,
    favorites_repo: FavoritesRepo,
    history_repo: HistoryRepo,
    scrobble_repo: database::ScrobbleRepo,
    album_repo: AlbumRepo,
    artist_repo: ArtistRepo,
    genre_repo: GenreRepo,
    scan_roots_repo: ScanRootsRepo,
    settings_repo: SettingsRepo,
    smart_playlist_repo: SmartPlaylistRepo,
    /// Durable EQ presets and their device/track bindings.
    eq_presets_repo: EqPresetsRepo,
    zone_repo: database::ZoneRepo,
    pub zone_coordinator: playback::ZoneCoordinator,

    artwork_service: ArtworkService,
    lyrics_service: LyricsService,
    waveform_service: WaveformService,
    crossfade_preview: CrossfadePreview,
    scanner_service: ScannerService,
    import_service: ImportService,
    /// Disk work issued from modals: tag write-back, duplicate deletion, the
    /// batch organizer, exports. One thread, one task at a time.
    file_tasks: FileTaskService,
    /// Text EQ-curve import/export. Owns its own worker; the UI only polls.
    preset_io: PresetIoService,
    /// Decodes the embedded AutoEQ corpus on first open, off the UI thread.
    autoeq_catalog: AutoEqCatalogService,
    mpris_service: MprisService,
    /// Loopback control for `shadowplayer-remote` and second-launch
    /// activation. `None` in a multi-instance process, which owns no
    /// transport.
    control_service: Option<ControlService>,
    loudness_service: LoudnessService,
    /// Ranking worker for the local For You feed.
    recommendation_service: RecommendationService,
    /// Background feature-extraction worker.
    recommendation_analysis_service: RecommendationAnalysisService,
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
    pub autotag_service: AutotagService,
    pub autotag_modal: AutotagModalState,
    pub artwork_fetch_service: ArtworkFetchService,
    pub artwork_fetch_modal: ArtworkFetchModalState,
    /// Room-correction measurement wizard.
    pub room_measurement: RoomMeasurementState,
    /// CD ripping, transcode export, and opt-in update jobs.
    pub media_tools_service: MediaToolsService,
    pub media_tools: crate::modals::MediaToolsModalState,

    /// Tracks belonging to the playlist currently selected in the manager.
    playlist_editor_tracks: Vec<domain::models::Track>,
    /// Previous frame's current-track id, used by the end-of-track sleep timer.
    prev_track_id: Option<domain::ids::TrackId>,
    /// Whether playback was running on the previous frame (sleep-timer edge detection).
    prev_playing: bool,

    /// Live filesystem watchers, one per scan root. Dropping one stops watching,
    /// so they must be kept alive for the life of the app.
    watchers: Vec<library::LibraryWatcher>,
    /// Roots reported as changed by the watchers, drained on the UI thread.
    watch_rx: crossbeam::channel::Receiver<PathBuf>,
    /// Sender handed to each watcher (kept so watchers can be rebuilt).
    watch_tx: crossbeam::channel::Sender<PathBuf>,
    /// A watched root that changed, pending a debounced rescan.
    watch_pending: Option<(PathBuf, std::time::Instant)>,
    /// Roots still to scan (startup catch-up and watcher-triggered rescans).
    scan_queue: std::collections::VecDeque<PathBuf>,
    /// Whether the next completed scan deserves a notification (user- or
    /// watcher-initiated) or should stay silent (startup catch-up).
    scan_toast_wanted: bool,
    /// Context used to wake the idle UI loop when a watched file changes.
    wake_ctx: Option<egui::Context>,
    /// Playlist staged for export, written once the save dialog returns.
    pending_playlist_export: Option<(String, Vec<library::M3uEntry>, library::PlaylistFormat)>,
    /// Duplicate-track finder state.
    duplicates: DuplicatesState,
    /// Batch organize / rename state.
    organize: OrganizeState,
    /// Watcher events are ignored until this instant. Our own file moves would
    /// otherwise look like external changes and start a needless rescan.
    watch_suppress_until: Option<std::time::Instant>,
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

        let track_repo = TrackRepo::new(db.clone());
        let track_dsp_repo = database::TrackDspRepo::new(db.clone());
        let playlist_repo = PlaylistRepo::new(db.clone());
        let favorites_repo = FavoritesRepo::new(db.clone());
        let history_repo = HistoryRepo::new(db.clone());
        let scrobble_repo = database::ScrobbleRepo::new(db.clone());
        let album_repo = AlbumRepo::new(db.clone());
        let artist_repo = ArtistRepo::new(db.clone());
        let genre_repo = GenreRepo::new(db.clone());
        let scan_roots_repo = ScanRootsRepo::new(db.clone());
        let settings_repo = SettingsRepo::new(db.clone());
        let smart_playlist_repo = SmartPlaylistRepo::new(db.clone());
        let eq_presets_repo = EqPresetsRepo::new(db.clone());
        let zone_repo = database::ZoneRepo::new(db.clone());
        let stored_zones = zone_repo.list_zones().unwrap_or_default();
        let stored_rules = zone_repo.list_rules().unwrap_or_default();
        let zone_coordinator = if stored_zones.is_empty() {
            playback::ZoneCoordinator::new(domain::zone::ZoneConfig::main_default())
        } else {
            playback::ZoneCoordinator::from_stored(stored_zones, stored_rules)
        };
        let coordinator = PlaybackCoordinator::new(session.clone(), db.clone());

        let artwork_service = ArtworkService::new();
        let lyrics_service = LyricsService::new();
        let waveform_service = WaveformService::new(db.clone());
        let loudness_service = LoudnessService::new(db.clone());
        let recommendation_service = RecommendationService::new(db.clone());
        let recommendation_analysis_service = RecommendationAnalysisService::new(db.clone());
        let recommendation_state = RecommendationState::default();
        let file_tasks = FileTaskService::new(&_cc.egui_ctx, db.clone());
        let scanner_service = ScannerService::new(db, artwork_service.manager());
        let import_service = ImportService::new();
        let preset_io = PresetIoService::new();
        let autoeq_catalog = AutoEqCatalogService::new();
        let mpris_service = MprisService::start();
        let (watch_tx, watch_rx) = crossbeam::channel::unbounded::<PathBuf>();

        let mut theme_manager = ThemeManager::new(&data_dir);
        let _ = theme_manager.write_example_theme();
        theme_manager.write_bundled_themes();
        theme_manager.load_all();

        let autotag_service = AutotagService::new();
        let autotag_modal = AutotagModalState::default();
        let artwork_fetch_service = ArtworkFetchService::new();
        let artwork_fetch_modal = ArtworkFetchModalState::default();

        let mut app = Self {
            session,
            coordinator,

            track_repo,
            track_dsp_repo,
            dsp_profile_track: None,
            zone_switch_track: None,
            dsp_track_base: None,
            playlist_repo,
            favorites_repo,
            history_repo,
            scrobble_repo,
            album_repo,
            artist_repo,
            genre_repo,
            scan_roots_repo,
            settings_repo,
            smart_playlist_repo,
            eq_presets_repo,
            zone_repo,
            zone_coordinator,

            artwork_service,
            lyrics_service,
            waveform_service,
            crossfade_preview: CrossfadePreview::new(),
            scanner_service,
            import_service,
            file_tasks,
            preset_io,
            autoeq_catalog,
            mpris_service,
            control_service,
            loudness_service,
            recommendation_service,
            recommendation_analysis_service,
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
            settings_last_save: std::time::Instant::now(),
            ui_scale_applied: false,
            ui_scale_grace: 0,

            theme_manager,
            autotag_service,
            autotag_modal,
            artwork_fetch_service,
            artwork_fetch_modal,
            room_measurement: RoomMeasurementState::default(),
            media_tools_service: MediaToolsService::new(),
            media_tools: crate::modals::MediaToolsModalState::default(),

            playlist_editor_tracks: Vec::new(),
            prev_track_id: None,
            prev_playing: false,

            watchers: Vec::new(),
            watch_rx,
            watch_tx,
            watch_pending: None,
            scan_queue: std::collections::VecDeque::new(),
            scan_toast_wanted: false,
            wake_ctx: Some(_cc.egui_ctx.clone()),
            pending_playlist_export: None,
            duplicates: DuplicatesState::default(),
            organize: OrganizeState::default(),
            watch_suppress_until: None,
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
        app.load_persisted_settings();
        app.recommendation_service
            .set_batch_size(app.dsp_state.settings_tab.recommendation_batch_size);
        app.recommendation_service.refresh_stats();
        // Durable presets live in their own table, not in the settings JSON.
        app.reload_eq_presets();
        app.crossfade_preview.set_preview(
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
        self.handle_dropped_files(&ctx);
        // 6. Global Keyboard Shortcuts
        self.handle_global_shortcuts(&ctx);

        // When the window is minimized nothing is visible on screen, so skip
        // telemetry/artwork/widget layout until restored. Service polling and
        // reactive transport updates above have already run.
        if !eval_holds_persistence() && ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.persist_settings_if_dirty();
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
            self.lyrics_service.ensure_loaded(t);
            self.artwork_service.ensure_loaded(&ctx, t);
        }

        let (active_lyrics, plain_lyrics) = current_track
            .as_ref()
            .map(|t| self.lyrics_service.get_lyrics_shared(&t.id))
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
            .and_then(|t| self.lyrics_service.source(&t.id));

        let playback = render::PlaybackView {
            current_track: current_track.as_ref(),
            telemetry: &telemetry,
            is_playing,
            active_lyrics: &active_lyrics,
            plain_lyrics: plain_lyrics.as_deref(),
            lyrics_source,
            active_lyric_idx,
        };

        if self.render_now_playing_full(ui, &ctx, &playback) {
            self.persist_settings_if_dirty();
            return;
        }
        if self.render_mini_player(ui, &playback) {
            self.persist_settings_if_dirty();
            return;
        }

        let window_w = ctx.content_rect().width();
        self.render_main_layout(ui, &ctx, window_w, &playback);

        self.render_modals(&ctx, playback.current_track);
        self.persist_settings_if_dirty();
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if !eval_holds_persistence() {
            self.save_persisted_settings();
        }
    }
}
