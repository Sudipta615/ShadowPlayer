//! The settings panel's persisted state, the action sink, and the borrowed
//! context the view supplies.

use super::index::SettingsCategory;
use audio_session::engine::config::{
    AudioBackend, BassManagementConfig, ChannelMixConfig, ChannelRoutingConfig, CrossfadeCurve,
    DacCorrectionConfig, DsdNoiseFilter, DsdOutput, FallbackPolicy, LfeConfig, LoudnessMode,
    NoiseShaper, PrecisionMode, ResamplerFilter, ResamplerQuality, SampleRatePolicy, SdmConfig,
    SpatialQuality, SpeedMode, SummationHeadroom, TransitionMode, UltrasonicFilter, VolumeMode,
};
use audio_session::engine::output::devices::OutputDeviceInfo;
use audio_session::engine::AudioSource;
use domain::ids::ScanRootId;
use domain::models::ScanRoot;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ─────────────────────────────────────────────────────────────────────────────
// State
// ─────────────────────────────────────────────────────────────────────────────

/// Experience persona mode for the Settings view:
/// - `Standard`: Curated high-fidelity playback, device selection, library, and appearance.
/// - `ProStudio`: Full mastering laboratory including spatial 3D radar, matrix FIR routing,
///   multitrack mix bus, DSD modulators, and batch utilities.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum SettingsViewMode {
    #[default]
    Standard,
    ProStudio,
}

/// Number of mix-bus slots the panel remembers lane state for. Mirrors the
/// engine's `MAX_MIX_SLOTS` (8); slots 0/1 are the transition pair, so the
/// lane editor addresses slots 2..`LANE_SLOTS - 1`.
pub const LANE_SLOTS: usize = 8;

/// One mix-bus lane as the panel remembers it: which source it carries and the
/// trim it applies. Both halves are persisted — the source so the lane comes
/// back on the next launch, the trim so it returns at the same level, pan and
/// mute.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneState {
    /// File the lane plays, or `None` for an empty slot. Lane sources are files
    /// because the engine opens a decoder per lane; the panel restores them
    /// into the same slot on the next launch.
    pub source: Option<PathBuf>,
    /// Linear lane gain in `[0, 1]` (the engine's lane-gain bound).
    pub gain: f32,
    /// Pan in `[-1, 1]`.
    pub pan: f32,
    /// Whether the lane contributes silence.
    pub muted: bool,
    /// Whether the lane is attached at all.
    pub active: bool,
}

impl Default for LaneState {
    fn default() -> Self {
        Self {
            source: None,
            gain: 1.0,
            pan: 0.0,
            muted: false,
            active: true,
        }
    }
}

impl LaneState {
    /// Whether this lane is the factory value (no source, nothing to replay).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn default_lanes() -> [LaneState; LANE_SLOTS] {
    std::array::from_fn(|_| LaneState::default())
}

/// Everything the settings panel needs to remember between launches.
///
/// Serde lives **on this struct** rather than on a hand-written mirror. The
/// mirror (`PersistentSettingsTabState`) listed 34 fields while the live struct
/// had more, so the two drifted: spatial screen placement, the mix-bus scratch
/// values and the capture fields silently reset on every launch, and nothing
/// caught the omission at compile time. Deriving here means a new field is
/// persisted unless it is explicitly skipped.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsTabState {
    pub active_category: SettingsCategory,
    pub view_mode: SettingsViewMode,

    /// The Settings search box. Scratch state: a query is not a preference.
    #[serde(skip)]
    pub search_query: String,

    /// Stream-URL form drafts (scratch, like the search box).
    #[serde(skip)]
    pub stream_url_draft: String,
    #[serde(skip)]
    pub stream_name_draft: String,

    // Playback
    pub speed: f32,
    pub pitch_semitones: f32,
    pub speed_mode: SpeedMode,
    pub transition_mode: TransitionMode,
    pub crossfade_duration_secs: f32,
    pub crossfade_curve: CrossfadeCurve,
    pub loudness_mode: LoudnessMode,

    // Output & Device
    pub output_backend: AudioBackend,
    pub output_device: String,
    pub sample_rate_policy: SampleRatePolicy,
    pub volume_mode: VolumeMode,
    pub bit_perfect: bool,
    /// Opt in to concurrent windows. Read before the database opens on the
    /// next launch, via the marker file the app keeps in step with this field.
    pub allow_multiple_instances: bool,
    pub dither_enabled: bool,
    pub resampler_quality: ResamplerQuality,
    pub fallback_policy: FallbackPolicy,
    /// Resampler filter family (FFT or one of the polyphase designs).
    pub resampler_filter: ResamplerFilter,
    /// Cutoff frequency ratio for polyphase resampling (0.85 ..= 0.999, default 0.95).
    pub resampler_cutoff_ratio: f32,
    /// Warmup silence duration in milliseconds (0..500 ms) sent to external DAC on start.
    pub dac_warmup_ms: u32,
    /// Final quantization noise shaper; applies on the next stream open.
    pub noise_shaper: NoiseShaper,
    /// Whitelist of output sample rates the engine may negotiate. An empty
    /// list means every hardware-supported rate is permitted.
    pub allowed_sample_rates: Vec<u32>,
    /// How DSD sources reach the DAC (PCM conversion, DoP, native DSD).
    pub dsd_output: DsdOutput,
    /// DSD→PCM decimation filter; applies on the next DSD stream.
    pub dsd_noise_filter: DsdNoiseFilter,
    /// Output-domain ultrasonic low-pass; applies live.
    pub ultrasonic_filter: UltrasonicFilter,
    /// PCM→SDM native-DSD conversion policy.
    pub sdm: SdmConfig,
    /// Multichannel scalar matrix and sparse FIR routes.
    pub channel_routing: ChannelRoutingConfig,
    /// Device/rate-keyed DAC correction profiles (distinct from room correction).
    pub dac_correction: DacCorrectionConfig,
    /// Engine processing profile, applied to the session on change.
    ///
    /// Persisted with `AppSettings` rather than here: the engine needs it at
    /// startup, before the UI (and this struct) exist.
    #[serde(skip)]
    pub audio_profile: domain::models::AudioProfileChoice,

    // Internal DSP precision (f32 vs f64 core). `None` until the user chooses,
    // so the engine's own persisted setting is never clobbered at startup.
    pub precision_mode: Option<PrecisionMode>,

    // Multichannel: subwoofer integration and up/downmix.
    pub bass_management: BassManagementConfig,
    pub lfe: LfeConfig,
    pub channel_mix: ChannelMixConfig,

    // Whole-chain named presets. Stored under their own key: they are a library
    // the user curates, not a setting, and a preset outlives the state it was
    // captured from.
    #[serde(skip)]
    pub chain_presets: Vec<crate::state::chain_preset::ChainPreset>,
    /// Scratch text for the preset name being typed.
    #[serde(skip)]
    pub chain_preset_draft_name: String,
    #[serde(skip)]
    pub chain_preset_draft_note: String,
    /// Index of the preset whose rename box is open.
    #[serde(skip)]
    pub chain_preset_renaming: Option<usize>,
    /// Scratch text for the inline rename box.
    #[serde(skip)]
    pub chain_preset_rename_buffer: String,
    /// Pending user-facing message about the last preset save/apply. Consumed
    /// by the app and shown as a toast.
    #[serde(skip)]
    pub chain_preset_notice: Option<String>,

    // CLAP plugin insert. The card only describes the plugin; everything that
    // changes it happens in the rack window.
    /// Live summary of the hosted plugin, refreshed by the app each frame.
    #[serde(skip)]
    pub clap: crate::state::clap_rack::ClapCardSummary,

    /// When the smart playlists are re-evaluated.
    ///
    /// A smart playlist is a saved query over the library, so the only
    /// question is when the query runs again.
    pub smart_refresh: domain::smart::SmartRefreshSettings,

    // Recommendation engine
    /// Show the local "For You" feed and learn from playback.
    pub recommendation_enabled: bool,
    /// How many tracks each refill appends.
    pub recommendation_batch_size: usize,
    /// How much audio the background analyser samples per track.
    pub recommendation_analysis_quality: crate::state::AnalysisQuality,

    // Library maintenance
    /// Set by the Settings > Library "Organize Files" button; the app raises the
    /// batch organizer and clears it.
    #[serde(skip)]
    pub request_organize: bool,
    /// Set by the CLAP card when the user asks for a plugin file; the app owns
    /// the native picker, so the card can only ask. A flag rather than an action
    /// because both settings surfaces can raise it and only one of them returns
    /// actions.
    #[serde(skip)]
    pub request_clap_library: bool,

    // Spatial
    /// Master bypass for the whole spatial stage. Without this, the HRTF/room
    /// controls wrote into a stage that still reported itself disabled.
    pub spatial_enabled: bool,
    pub spatial_quality: SpatialQuality,
    pub hrtf_profile: String,
    pub listener_smoothing_ms: f32,
    pub listener_max_rate: f32,
    /// Head orientation in degrees, independent of the virtual centre.
    pub listener_yaw_deg: f32,
    pub room_enabled: bool,
    pub room_width: f32,
    pub room_depth: f32,
    pub room_height: f32,
    pub room_absorption: f32,
    pub room_rt60_ms: f32,
    pub room_wet: f32,
    pub air_absorption_enabled: bool,
    pub voice_budget_enabled: bool,
    pub voice_capacity: usize,
    /// Azimuth of the virtual centre, driven by the soundstage radar.
    pub screen_center_az: f32,
    pub screen_half_w: f32,
    pub screen_elevation: f32,
    pub screen_gain: f32,

    // Mix Bus
    #[serde(skip)]
    pub add_track_path: String,
    /// Lane the mix-bus editor is currently addressing.
    pub track_slot: u8,
    /// Per-slot lane state, indexed by mix-bus slot. Persisted so a lane's
    /// source, gain, pan and mute survive a relaunch; the source is re-opened
    /// and the trim replayed once at startup by `sync_all_to_session`.
    #[serde(default = "default_lanes")]
    pub lanes: [LaneState; LANE_SLOTS],
    pub aux_enabled: bool,
    pub aux_return_gain: f32,
    /// Automatic summation-headroom law for the N-input mix bus. `Off` keeps
    /// the historical unity-per-input sum.
    #[serde(default)]
    pub bus_summation: SummationHeadroom,
    pub duck_source_slot: u8,
    pub duck_threshold_db: f32,
    pub duck_depth_db: f32,
    pub duck_attack_ms: f32,
    pub duck_release_ms: f32,

    // Capture & Tools
    pub capture_path: String,
    pub capture_device: String,
    /// Opt in to GitHub release checks. Off by default; no check runs until
    /// the user enables it and presses Check.
    pub update_check_enabled: bool,
    pub stereo_enhancer_enabled: bool,
    pub loudness_tag_path: String,
    /// When set, the library ReplayGain scan also writes the measured values
    /// into each file's tags. Off by default: the app never modifies files
    /// without explicit consent.
    pub loudness_write_tags: bool,

    // Library input
    #[serde(skip)]
    pub new_scan_path: String,

    // Audio Converter
    pub converter_format: media_tools::transcode::OutputFormat,
    pub converter_sample_rate: u32,
    pub converter_channels: u8,
    pub converter_copy_tags: bool,
    pub converter_overwrite: bool,
    pub converter_output_dir: PathBuf,
    pub converter_naming_pattern: String,
    #[serde(skip)]
    pub converter_input_files: Vec<PathBuf>,
    #[serde(skip)]
    pub converter_status_message: Option<String>,

    // Themes & Appearance state
    #[serde(skip)]
    pub theme_gallery: crate::theme::ThemeGalleryState,
    #[serde(skip)]
    pub theme_editor: crate::theme::ThemeEditorState,
    /// Disable hover and transition animations for users who are sensitive to
    /// motion. Explicitly timed fades consult [`crate::theme::Theme::motion_time`].
    pub reduce_motion: bool,
    /// Interface scale (egui zoom factor). Persisted in `AppSettings`, not in
    /// this blob, because the next launch has to apply it before the first
    /// frame; this is the live projection the Appearance card edits.
    #[serde(skip)]
    pub ui_scale: f32,

    // Legacy collapsible section flags preserved for compatibility
    pub section_playback: bool,
    pub section_output: bool,
    pub section_spatial: bool,
    pub section_mixbus: bool,
    pub section_capture: bool,
    pub section_advanced: bool,
}

impl SettingsTabState {
    /// The persisted state for one mix-bus slot, or the factory lane when the
    /// slot is outside the bus bound.
    pub fn lane_state(&self, slot: u8) -> LaneState {
        self.lanes.get(slot as usize).cloned().unwrap_or_default()
    }

    /// Mutable access to one slot's lane; `None` for an out-of-range slot.
    pub fn lane_state_mut(&mut self, slot: u8) -> Option<&mut LaneState> {
        self.lanes.get_mut(slot as usize)
    }

    /// First mix-bus slot with no lane and no source, i.e. where a newly added
    /// lane can be placed without losing another lane's persisted trim.
    pub fn first_free_lane_slot(&self) -> Option<u8> {
        (2..LANE_SLOTS)
            .find(|&slot| self.lanes[slot].source.is_none())
            .map(|slot| slot as u8)
    }
}

impl Default for SettingsTabState {
    fn default() -> Self {
        Self {
            active_category: SettingsCategory::Playback,
            view_mode: SettingsViewMode::Standard,
            search_query: String::new(),
            stream_url_draft: String::new(),
            stream_name_draft: String::new(),

            speed: 1.0,
            pitch_semitones: 0.0,
            speed_mode: SpeedMode::Varispeed,
            transition_mode: TransitionMode::Gapless,
            crossfade_duration_secs: 3.0,
            crossfade_curve: CrossfadeCurve::ConstantPower,
            loudness_mode: LoudnessMode::Off,

            output_backend: AudioBackend::default(),
            output_device: String::new(),
            sample_rate_policy: SampleRatePolicy::FollowTrack,
            volume_mode: VolumeMode::SoftwareOnly,
            bit_perfect: false,
            allow_multiple_instances: false,
            dither_enabled: true,
            resampler_quality: ResamplerQuality::HighQuality,
            fallback_policy: FallbackPolicy::Allow,
            resampler_filter: ResamplerFilter::Fft,
            resampler_cutoff_ratio: 0.95,
            dac_warmup_ms: 0,
            noise_shaper: NoiseShaper::Tpdf,
            allowed_sample_rates: Vec::new(),
            dsd_output: DsdOutput::PcmConvert,
            dsd_noise_filter: DsdNoiseFilter::Standard,
            ultrasonic_filter: UltrasonicFilter::Off,
            sdm: SdmConfig::default(),
            channel_routing: ChannelRoutingConfig::default(),
            dac_correction: DacCorrectionConfig::default(),
            audio_profile: domain::models::AudioProfileChoice::default(),
            precision_mode: None,
            bass_management: BassManagementConfig::default(),
            lfe: LfeConfig::default(),
            channel_mix: ChannelMixConfig::default(),

            chain_presets: Vec::new(),
            chain_preset_draft_name: String::new(),
            chain_preset_draft_note: String::new(),
            chain_preset_renaming: None,
            chain_preset_rename_buffer: String::new(),
            chain_preset_notice: None,
            clap: crate::state::clap_rack::ClapCardSummary::default(),
            smart_refresh: domain::smart::SmartRefreshSettings::default(),
            recommendation_enabled: true,
            recommendation_batch_size: 12,
            recommendation_analysis_quality: crate::state::AnalysisQuality::default(),
            request_organize: false,
            request_clap_library: false,

            spatial_enabled: false,
            spatial_quality: SpatialQuality::High,
            hrtf_profile: String::new(),
            listener_smoothing_ms: 50.0,
            listener_max_rate: 0.0,
            listener_yaw_deg: 0.0,
            room_enabled: false,
            room_width: 5.0,
            room_depth: 4.0,
            room_height: 2.5,
            room_absorption: 0.3,
            room_rt60_ms: 400.0,
            room_wet: 0.15,
            air_absorption_enabled: false,
            voice_budget_enabled: false,
            voice_capacity: 32,
            screen_center_az: 0.0,
            screen_half_w: 30.0,
            screen_elevation: 0.0,
            screen_gain: 1.0,

            add_track_path: String::new(),
            track_slot: 2,
            lanes: default_lanes(),
            aux_enabled: false,
            aux_return_gain: 1.0,
            bus_summation: SummationHeadroom::Off,
            duck_source_slot: 0,
            duck_threshold_db: -18.0,
            duck_depth_db: 12.0,
            duck_attack_ms: 10.0,
            duck_release_ms: 200.0,

            capture_path: String::new(),
            capture_device: String::new(),
            update_check_enabled: false,
            stereo_enhancer_enabled: false,
            loudness_tag_path: String::new(),
            loudness_write_tags: false,

            new_scan_path: String::new(),

            converter_format: media_tools::transcode::OutputFormat::Flac { bit_depth: 24 },
            converter_sample_rate: 0,
            converter_channels: 0,
            converter_copy_tags: true,
            converter_overwrite: false,
            converter_output_dir: PathBuf::new(),
            converter_naming_pattern: "{artist}/{album}/{track} - {title}".to_string(),
            converter_input_files: Vec::new(),
            converter_status_message: None,

            theme_gallery: crate::theme::ThemeGalleryState::default(),
            theme_editor: crate::theme::ThemeEditorState::default(),
            reduce_motion: false,
            ui_scale: crate::layout::UI_SCALE_DEFAULT,

            section_playback: true,
            section_output: false,
            section_spatial: false,
            section_mixbus: false,
            section_capture: false,
            section_advanced: false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Actions
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct SettingsTabActions {
    // Playback
    pub speed_changed: Option<f32>,
    pub pitch_changed: Option<f32>,
    pub speed_mode_changed: Option<SpeedMode>,
    pub transition_mode_changed: Option<TransitionMode>,
    pub crossfade_config_changed: bool,
    pub crossfade_curve_changed: Option<CrossfadeCurve>,
    /// Play or stop the three-second crossfade audition.
    pub toggle_crossfade_preview: bool,
    pub loudness_mode_changed: Option<LoudnessMode>,

    // Output
    pub backend_changed: Option<AudioBackend>,
    pub device_changed: Option<String>,
    pub sample_rate_policy_changed: Option<SampleRatePolicy>,
    pub volume_mode_changed: Option<VolumeMode>,
    pub bit_perfect_changed: Option<bool>,
    pub dither_changed: Option<bool>,
    pub resampler_quality_changed: Option<ResamplerQuality>,
    pub fallback_policy_changed: Option<FallbackPolicy>,
    pub resampler_filter_changed: Option<ResamplerFilter>,
    pub resampler_cutoff_ratio_changed: Option<f32>,
    pub dac_warmup_ms_changed: Option<u32>,
    pub noise_shaper_changed: Option<NoiseShaper>,
    pub allowed_sample_rates_changed: Option<Vec<u32>>,
    pub dsd_output_changed: Option<DsdOutput>,
    pub dsd_noise_filter_changed: Option<DsdNoiseFilter>,
    pub ultrasonic_filter_changed: Option<UltrasonicFilter>,
    pub sdm_config_changed: Option<SdmConfig>,
    pub channel_routing_changed: Option<ChannelRoutingConfig>,
    pub dac_correction_changed: Option<DacCorrectionConfig>,
    /// The engine processing profile changed (Consumer / Fidelity / Low power).
    pub audio_profile_changed: Option<domain::models::AudioProfileChoice>,
    pub precision_mode_changed: Option<PrecisionMode>,
    pub bass_management_changed: Option<BassManagementConfig>,
    /// Open the acoustic alignment and speaker setup wizard.
    pub open_speaker_setup: bool,
    pub lfe_changed: Option<LfeConfig>,
    pub channel_mix_changed: Option<ChannelMixConfig>,
    pub open_asio_panel: bool,
    pub clear_output_profile: bool,

    // Spatial
    /// The whole spatial stage was enabled or bypassed.
    pub spatial_enabled_changed: Option<bool>,
    pub spatial_quality_changed: Option<SpatialQuality>,
    pub hrtf_profile_changed: Option<String>,
    pub listener_tracking_changed: bool,
    pub spatial_room_changed: bool,
    pub spatial_screen_changed: bool,
    /// The listener's head orientation changed.
    pub spatial_listener_changed: bool,
    /// Air absorption was switched on or off.
    pub air_absorption_changed: Option<bool>,
    pub voice_budget_changed: bool,

    // Mix Bus
    /// Lane attachment request: the mix-bus slot the panel assigned (so the
    /// source and its trim stay together) plus the file to open.
    pub add_track: Option<(u8, AudioSource)>,
    pub remove_track: Option<u8>,
    pub track_gain_changed: Option<(u8, f32)>,
    pub track_pan_changed: Option<(u8, f32)>,
    pub track_mute_changed: Option<(u8, bool)>,
    pub track_active_changed: Option<(u8, bool)>,
    pub aux_changed: bool,
    pub duck_tracks: bool,
    /// The user selected a different mix-bus summation-headroom law.
    pub bus_summation_changed: Option<SummationHeadroom>,

    // Chain presets (whole-chain named profiles)
    /// Save the current chain under this name (replacing a same-named preset).
    pub chain_preset_save: Option<String>,
    /// Apply the preset at this index.
    pub chain_preset_apply: Option<usize>,
    /// Delete the preset at this index.
    pub chain_preset_delete: Option<usize>,
    /// Rename the preset at this index to the given name.
    pub chain_preset_rename: Option<(usize, String)>,

    // CLAP plugin insert
    /// Open the plugin rack window.
    pub clap_open_rack: bool,
    /// Open the native picker for a `.clap` library file.
    pub clap_choose_library: bool,
    /// Unload the hosted plugin.
    pub clap_unload: bool,

    // Capture
    pub start_capture: bool,
    pub stop_capture: bool,

    // Tools: the workshop, CD, transcode, and opt-in updates
    pub open_room_measurement: bool,
    pub open_cd_ripper: bool,
    pub open_transcode_export: bool,
    pub open_update_check: bool,

    // Advanced
    pub stereo_enhancer_changed: Option<bool>,
    pub write_loudness_tags: Option<String>,
    pub recover_stream: bool,
    /// User pressed "Scan Library" — analyse every track lacking loudness data.
    pub scan_loudness_library: bool,
    /// User pressed "Cancel" during a loudness scan.
    pub cancel_loudness_scan: bool,

    // Library & Appearance
    pub trigger_scan: Option<PathBuf>,
    pub remove_scan_root: Option<ScanRootId>,
    pub toggle_theme: bool,
    /// The interface language changed. `None` means "follow the environment".
    pub locale_changed: Option<String>,
    /// User pressed "Import Songs…" — open the native file picker.
    pub import_files: bool,
    /// User pressed "Import Folder…" — open the native folder picker.
    pub import_folder: bool,
    /// User pressed "Open M3U…" — open the native playlist picker.
    pub import_playlist: bool,
    /// User pressed "Find Duplicates" — open the duplicate finder.
    pub find_duplicates: bool,
    /// Back the whole library up to a file the user picks.
    pub backup_library: bool,
    /// Add an internet stream URL (name, url) as a library track.
    pub add_stream_url: Option<(String, String)>,
    /// Pick a backup to restore (staged; applied on next launch).
    pub restore_library: bool,
    /// User pressed "Fetch Missing Artwork".
    pub open_artwork_fetch: bool,

    // Recommendation engine
    pub recommendation_enabled_changed: Option<bool>,
    pub recommendation_batch_size_changed: Option<usize>,
    pub recommendation_analysis_quality_changed: Option<crate::state::AnalysisQuality>,
    /// User pressed "Analyze library" in the Recommendation card.
    pub start_recommendation_analysis: bool,
    /// User pressed "Cancel" during a library analysis.
    pub cancel_recommendation_analysis: bool,
    /// User pressed "Clear listening history".
    pub clear_recommendation_history: bool,

    // Themes & Gallery actions
    pub preview_theme: Option<String>,
    pub apply_theme: Option<String>,
    pub cancel_theme_preview: bool,
    pub reload_themes: bool,
    pub import_theme: bool,
    pub reduce_motion_changed: Option<bool>,
    /// The interface scale slider changed (egui zoom factor, 0.8–1.5).
    pub ui_scale_changed: Option<f32>,

    // Audio Converter actions
    pub start_file_conversion: bool,
    pub cancel_file_conversion: bool,
    pub pick_converter_dir: bool,
    pub pick_converter_files: bool,
    pub clear_converter_queue: bool,
}

// ─────────────────────────────────────────────────────────────────────────────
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_saved_before_the_output_fields_existed_still_load() {
        let state: SettingsTabState = serde_json::from_str("{}").expect("old settings JSON");
        assert_eq!(state.resampler_cutoff_ratio, 0.95);
        assert_eq!(state.dac_warmup_ms, 0);
        assert!(
            state.allowed_sample_rates.is_empty(),
            "an absent whitelist means every hardware-supported rate stays available"
        );
    }

    #[test]
    fn lane_state_round_trip_and_old_settings_default_it() {
        // Settings written before per-slot lane state existed have no array;
        // every lane must load at its factory value rather than panic or zero
        // out a lane's level.
        let old: SettingsTabState = serde_json::from_str("{}").expect("old settings JSON");
        assert_eq!(old.lane_state(2), LaneState::default());
        assert!(old.lane_state(2).is_default());
        assert_eq!(old.first_free_lane_slot(), Some(2));

        let mut state = SettingsTabState::default();
        {
            let lane = state.lane_state_mut(3).expect("slot 3 is addressable");
            lane.source = Some(PathBuf::from("/music/reference.wav"));
            lane.gain = 0.25;
            lane.pan = -0.5;
            lane.muted = true;
            lane.active = false;
        }
        // A lane with a source is not a free slot, so the next add goes to 2.
        assert_eq!(state.first_free_lane_slot(), Some(2));

        let json = serde_json::to_string(&state).unwrap();
        let back: SettingsTabState = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back.lane_state(3),
            LaneState {
                source: Some(PathBuf::from("/music/reference.wav")),
                gain: 0.25,
                pan: -0.5,
                muted: true,
                active: false,
            }
        );
        // Other lanes keep their own state: switching the editor slot must not
        // carry one lane's values onto another.
        assert_eq!(back.lane_state(2), LaneState::default());
        assert!(back.lane_state(LANE_SLOTS as u8).is_default());
    }

    #[test]
    fn the_new_output_fields_round_trip() {
        let state = SettingsTabState {
            resampler_cutoff_ratio: 0.87,
            dac_warmup_ms: 120,
            allowed_sample_rates: vec![44_100, 96_000],
            ..Default::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: SettingsTabState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.resampler_cutoff_ratio, 0.87);
        assert_eq!(back.dac_warmup_ms, 120);
        assert_eq!(back.allowed_sample_rates, vec![44_100, 96_000]);
    }

    #[test]
    fn settings_view_mode_round_trips_and_defaults_to_standard() {
        let state: SettingsTabState = serde_json::from_str("{}").expect("default settings");
        assert_eq!(state.view_mode, SettingsViewMode::Standard);

        let pro_state = SettingsTabState {
            view_mode: SettingsViewMode::ProStudio,
            ..Default::default()
        };
        let json = serde_json::to_string(&pro_state).unwrap();
        let back: SettingsTabState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.view_mode, SettingsViewMode::ProStudio);
    }
}
