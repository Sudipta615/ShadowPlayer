//! The background services and workers the application façade owns.
//!
//! Each service owns its own thread or native resource and talks to the UI
//! through channels; `ShadowPlayerApp` used to hold seventeen of them as
//! individual fields. They are one collaborator, composed here so the
//! orchestrator keeps only the handles it actually routes between.
//!
//! Fields are `pub(super)` because only the `app` module tree drives them.
//! Construction lives here too: the scanner needs the artwork service's
//! manager, so the order is a property of this struct rather than a detail
//! every caller has to repeat.

use database::Database;
use eframe::egui;

use crate::services::{
    ArtworkFetchService, ArtworkService, AutoEqCatalogService, AutotagService, ControlService,
    CrossfadePreview, FileTaskService, ImportService, LoudnessService, LyricsService,
    MediaToolsService, MprisService, PresetIoService, RecommendationAnalysisService,
    RecommendationService, ScannerService, WaveformService,
};

/// One handle per background service the UI polls or sends to.
pub(super) struct Services {
    pub(super) artwork: ArtworkService,
    pub(super) artwork_fetch: ArtworkFetchService,
    pub(super) autoeq_catalog: AutoEqCatalogService,
    pub(super) autotag: AutotagService,
    /// Loopback control; `None` in a multi-instance process, which owns no
    /// transport.
    pub(super) control: Option<ControlService>,
    pub(super) crossfade_preview: CrossfadePreview,
    pub(super) file_tasks: FileTaskService,
    pub(super) import: ImportService,
    pub(super) loudness: LoudnessService,
    pub(super) lyrics: LyricsService,
    pub(super) media_tools: MediaToolsService,
    pub(super) mpris: MprisService,
    pub(super) preset_io: PresetIoService,
    pub(super) recommendation: RecommendationService,
    pub(super) recommendation_analysis: RecommendationAnalysisService,
    pub(super) scanner: ScannerService,
    pub(super) waveform: WaveformService,
}

impl Services {
    /// Start every service on one shared database handle.
    pub(super) fn new(db: &Database, ctx: &egui::Context, control: Option<ControlService>) -> Self {
        // The scanner reads artwork through the artwork service's manager, so
        // that one is constructed first.
        let artwork = ArtworkService::new();
        let scanner = ScannerService::new(db.clone(), artwork.manager());
        Self {
            artwork,
            artwork_fetch: ArtworkFetchService::new(),
            autoeq_catalog: AutoEqCatalogService::new(),
            autotag: AutotagService::new(),
            control,
            crossfade_preview: CrossfadePreview::new(),
            file_tasks: FileTaskService::new(ctx, db.clone()),
            import: ImportService::new(),
            loudness: LoudnessService::new(db.clone()),
            lyrics: LyricsService::new(),
            media_tools: MediaToolsService::new(),
            mpris: MprisService::start(),
            preset_io: PresetIoService::new(),
            recommendation: RecommendationService::new(db.clone()),
            recommendation_analysis: RecommendationAnalysisService::new(db.clone()),
            scanner,
            waveform: WaveformService::new(db.clone()),
        }
    }
}
