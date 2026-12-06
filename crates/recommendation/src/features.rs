//! Audio feature extraction: per-track descriptors and serialised feature vectors.
//!
//! Bump `FEATURE_SCHEMA_VERSION` when semantics change.
//!
//! Façade: the vector format lives in `vector`, the analysis pipeline in
//! `analysis`, and the FFT/windowing/plan helpers in their own modules.

mod analysis;
mod fft;
mod helpers;
mod plan;
mod vector;

pub(crate) use fft::RealFft;
pub(crate) use helpers::{estimate_tempo, log_frequency_normalized, quantile_sorted};
pub(crate) use plan::AnalysisPlan;

pub use analysis::{analyze_track, AnalysisConfig, AnalysisError, AnalysisProfile, AnalysisResult};
pub use vector::{
    FeatureCodecError, FeatureVector, FEATURE_COUNT, FEATURE_NAMES, FEATURE_SCHEMA_VERSION,
    FEATURE_WEIGHTS, SERIALIZED_FEATURE_LEN,
};

use vector::{CHROMA_HIGH_HZ, CHROMA_LOW_HZ, CHROMA_MASK};

#[cfg(test)]
mod tests;
