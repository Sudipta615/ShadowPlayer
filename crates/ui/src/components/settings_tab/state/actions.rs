//! The settings panel's action sink: what the view asks the app to apply.

use audio_session::engine::config::{
    AudioBackend, BassManagementConfig, ChannelMixConfig, ChannelRoutingConfig, CrossfadeCurve,
    DacCorrectionConfig, DsdNoiseFilter, DsdOutput, FallbackPolicy, LfeConfig, LoudnessMode,
    NoiseShaper, PrecisionMode, ResamplerFilter, ResamplerQuality, SampleRatePolicy, SdmConfig,
    SpatialQuality, SpeedMode, SummationHeadroom, TransitionMode, UltrasonicFilter, VolumeMode,
};
use audio_session::engine::AudioSource;
use domain::ids::ScanRootId;
use std::path::PathBuf;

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
