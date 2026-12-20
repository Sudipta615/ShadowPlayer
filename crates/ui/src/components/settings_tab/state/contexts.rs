//! Borrowed live context the app supplies to the settings view each frame.

use audio_session::engine::config::AudioBackend;
use audio_session::engine::output::devices::OutputDeviceInfo;
use domain::models::ScanRoot;
use std::path::PathBuf;

// Extra Context for rich view
// ─────────────────────────────────────────────────────────────────────────────

/// The crossfade audition's live state, supplied by the app that owns the
/// preview output stream.
#[derive(Default, Clone, Copy)]
pub struct CrossfadePreviewContext<'a> {
    pub playing: bool,
    /// Downsampled envelope of the rendered demo, 0.0–1.0.
    pub peaks: &'a [f32],
    /// How far through the three-second loop the sound is, 0.0–1.0.
    pub progress: f32,
    pub error: Option<&'a str>,
}

#[derive(Default)]
pub struct SettingsExtraContext<'a> {
    /// Read back the applied profile independently of the requested settings.
    pub engine_settings: Option<&'a audio_session::engine::playback_info::EngineSettings>,
    /// Live preview state for the Track Transitions card.
    pub crossfade_preview: CrossfadePreviewContext<'a>,
    pub scan_roots: &'a [ScanRoot],
    pub track_count: usize,
    pub is_scanning: bool,
    pub is_dark_theme: bool,
    pub theme_manager: Option<&'a crate::theme::ThemeManager>,
    /// A native import picker is currently open (disables the import buttons).
    pub import_active: bool,
    /// Directories that individual songs were imported from, newest first.
    pub imported_dirs: &'a [PathBuf],
    /// Library-wide loudness scan is in progress.
    pub loudness_running: bool,
    /// Tracks analysed so far in the current/last loudness scan.
    pub loudness_done: usize,
    /// Total tracks queued in the current loudness scan.
    pub loudness_total: usize,
    /// Current/last loudness scan status line.
    pub loudness_current: &'a str,
    /// Whether any loudness scan has finished (successfully or not).
    pub loudness_has_run: bool,
    /// Round-trip output latency reported by the backend, in milliseconds.
    pub latency_ms: f32,
    /// Backend the settings asked for.
    pub requested_backend: Option<AudioBackend>,
    /// Backend the engine actually opened. Differs from
    /// [`Self::requested_backend`] when the native path was unavailable and the
    /// engine fell back — which the user needs to see, because the fallback is
    /// shared-mode.
    pub actual_backend: Option<AudioBackend>,
    /// The full negotiated output snapshot. Shared with the Bit-Perfect modal
    /// so both surfaces render exactly the same facts.
    pub output_info: Option<&'a audio_session::engine::output::OutputInfo>,
    /// Per-track apodizing guidance from the decode loop (read-only).
    pub apodizing: Option<&'a audio_session::engine::dsp::apodizing::ApodizingReport>,
    /// The output devices the *selected* backend can open.
    ///
    /// Each backend enumerates its own devices, so a device chosen from this
    /// list is the device the engine will actually open. A list built from
    /// cpal would be wrong for every native backend: cpal's WASAPI backend
    /// opens shared-mode streams, and the ASIO drivers are not in cpal's list
    /// at all.
    pub output_devices: &'a [OutputDeviceInfo],
    /// Mean DSP graph-rebuild cost in milliseconds.
    pub graph_build_ms: f64,
    /// Number of DSP graph rebuilds since startup.
    pub graph_builds: u64,
    /// The saved language preference.
    ///
    /// Empty means "follow the environment". The picker shows what is
    /// stored, not what is active, so the user can see that the choice is
    /// "the system decides" even when the system happens to speak German.
    pub locale: &'a str,
    /// File converter worker is currently transcoding.
    pub converter_busy: bool,
    /// Progress of the converter worker (done, total, current file name).
    pub converter_progress: Option<(usize, usize, String)>,
    /// Activity message of the converter worker.
    pub converter_activity: &'a str,
    /// Recommendation engine counters and analysis progress.
    pub recommendation: RecommendationSettingsContext<'a>,
}

/// Live recommendation counters, supplied by the app that owns the workers.
#[derive(Default, Clone, Copy)]
pub struct RecommendationSettingsContext<'a> {
    pub analyzed: usize,
    pub total: usize,
    pub feedback: usize,
    pub analysis_running: bool,
    pub analysis_done: usize,
    pub analysis_total: usize,
    pub analysis_failed: usize,
    /// File currently being analysed, or the last status line.
    pub analysis_current: &'a str,
}
