//! Engine configuration types.
//!
//! The crate is organized into focused modules — [`enums`], [`dsp_config`],
//! [`rate_policy`], [`engine_config`], and [`config_file`] — all re-exported at
//! the crate root so the public API remains `config::TypeName`.

mod config_file;
mod dsp_config;
mod engine_config;
mod enums;
mod eq_text;
mod eq_width;
mod fx_config;
mod rate_policy;
mod scene_config;
mod spatial_render;
mod versioned;
pub mod versioned_state;

pub use config_file::{load_file_warnings, ConfigFileError};
pub use dsp_config::{
    BandConfig, BassEnhancerConfig, BassManagementConfig, CaptureConfig, ChannelEqConfig,
    ChannelEqEntry, ChannelMixConfig, ChannelMixTemplate, ChannelRoutingConfig, ChannelTrimConfig,
    ChannelTrimEntry, ConvolutionConfig, CorrectionConfig, CorrectionPhaseMode, CorrectionTarget,
    CrossfadeConfig, CrossfeedConfig, CrossoverFilterType, CrossoverSlope, DacCorrectionConfig,
    DacCorrectionProfileConfig, DynamicEqBandConfig, DynamicEqConfig, EqBandConfig, EqConfig,
    EqMode, EqPreset, GraphicEqConfig, GraphicEqLayout, LfeConfig, LimiterConfig, LimiterMode,
    LoudnessConfig, MatrixFirRouteConfig, MultibandCompressorConfig, SdmConfig,
    StereoEnhancerConfig, TalkbackConfig, ToneConfig,
};
pub use engine_config::{
    default_resampler_cutoff_ratio, AuxBusConfig, ConfigIssue, ConfigIssueKind, ConfigSeverity,
    ConfigValidation, EndpointConfig, EngineConfig, EnginePreset, PluginHostConfig,
    PluginSlotConfig, SlotSendConfig, SlotTrimEntry, SpatialConfig, SpatialRoomConfig,
};
pub use enums::{
    AudioBackend, ChannelPolicy, CompressorDetector, CrossfadeCurve, CrossfeedProfile,
    DitherPolicy, DsdNoiseFilter, DsdOutput, FallbackPolicy, FilterType, LoudnessMode, NoiseShaper,
    OutputAccessMode, OutputAccessState, PerformanceMode, PrecisionMode, QualityLatencyProfile,
    RateFallbackPolicy, ResamplerFilter, ResamplerQuality, ResamplerQualityInfo, SdmModulator,
    SdmRate, SpeedMode, SummationHeadroom, TimeStretchQuality, TransitionMode, UltrasonicFilter,
    VolumeMode,
};
pub use eq_text::{
    parse_curve, write_graphic, write_parametric, EqTextError, ImportedCurve, MAX_FREQ_HZ,
    MAX_GAIN_DB, MAX_Q, MIN_FREQ_HZ, MIN_Q,
};
pub use eq_width::{
    hz_from_q, octaves_from_q, q_from_hz, q_from_octaves, q_from_slope, slope_from_q, Bandwidth,
    MAX_OCTAVES, MAX_SLOPE, MIN_OCTAVES, MIN_SLOPE,
};
pub use fx_config::{
    ChorusConfig, DelayConfig, DistortionConfig, DistortionShape, EffectSettings, FlangerConfig,
    FxConfig, FxEffect, PhaserConfig,
};
pub use rate_policy::{apply_fallback, base_rate, clock_family, nearest_rate, SampleRatePolicy};
pub use scene_config::{
    is_valid_role, BassIntent, CurveQuatConfig, CurveScalarConfig, CurveVec3Config,
    SceneListenerConfig, SpatialAutomationConfig, SpatialBedConfig, SpatialCueConfig,
    SpatialFieldConfig, SpatialObjectConfig, SpatialSceneConfig,
};
pub use spatial_render::{
    PsychoacousticBassConfig, SpatialBassConfig, SpatialBassMode, SpatialMeterConfig,
    SpatialQuality, SpatialVoiceConfig, VoicePriority,
};
pub use versioned::{migrate_step, ConfigLoadError, VersionedConfig, CONFIG_VERSION};
pub use versioned_state::{
    migrate_json_value, DspState, EngineState, GraphState, NodeState, OutputProfileState,
    PluginState, SpatialSceneState, StateMigrationError, VersionedEnvelope, CURRENT_ENGINE_VERSION,
    STATE_SCHEMA_VERSION,
};

pub mod types {
    pub mod enums {
        pub use crate::{CrossfeedProfile, ResamplerQuality};
    }
}
