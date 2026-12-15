pub mod artwork_fetch_service;
pub mod artwork_service;
pub mod autoeq_catalog_service;
pub mod autotag_service;
pub mod control_service;
pub mod crossfade_preview;
pub mod error;
pub mod file_task_service;
pub mod import_service;
pub mod loudness_service;
pub mod lyrics_service;
pub mod media_tools_service;
pub mod mpris_service;
pub mod preset_io_service;
pub mod recommendation_analysis_service;
pub mod recommendation_service;
pub mod scanner_service;
pub mod transport;
pub mod waveform_service;

pub use artwork_fetch_service::{ArtworkFetchEvent, ArtworkFetchProgress, ArtworkFetchService};
pub use artwork_service::ArtworkService;
pub use autoeq_catalog_service::AutoEqCatalogService;
pub use autotag_service::{
    AutotagMatch, AutotagOutcome, AutotagProgress, AutotagResult, AutotagService,
};
pub use control_service::{
    activate_existing_instance, multi_instance_enabled, read_endpoint, send_control_command,
    set_multi_instance_enabled, ControlEndpoint, ControlRequest, ControlResponse, ControlService,
};
pub use crossfade_preview::CrossfadePreview;
pub use error::ServiceError;
pub use file_task_service::{FileTask, FileTaskEvent, FileTaskService};
pub use import_service::{ImportKind, ImportResult, ImportService};
pub use loudness_service::{LoudnessProgress, LoudnessService};
pub use lyrics_service::{LyricsService, LyricsSource};
pub use media_tools_service::{MediaToolEvent, MediaToolsService};
pub use mpris_service::{MprisCommand, MprisService, MprisSnapshot};
pub use preset_io_service::{PresetIoEvent, PresetIoService};
pub use recommendation_analysis_service::{
    RecommendationAnalysisEvent, RecommendationAnalysisProgress, RecommendationAnalysisService,
};
pub use recommendation_service::{
    RecommendationEvent, RecommendationService, RecommendationSnapshot, RecommendationStats,
};
pub use scanner_service::ScannerService;
pub use transport::{
    apply_mpris_command, clamp_mpris_rate, loop_status_choice, loop_status_mpris, TransportHost,
    TransportOutcome, MAX_MPRIS_RATE, MIN_MPRIS_RATE,
};
pub use waveform_service::WaveformService;

/// Spawn a named background worker, or abort with the reason.
///
/// Thread creation only fails when the process cannot allocate one (resource
/// exhaustion). A service whose progress state says "running" while its worker
/// never started would be a lie to the user, so this fails loudly and names
/// the worker instead of letting the UI pretend.
pub(crate) fn spawn_worker(
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .unwrap_or_else(|e| panic!("failed to spawn {name} worker: {e}"))
}
