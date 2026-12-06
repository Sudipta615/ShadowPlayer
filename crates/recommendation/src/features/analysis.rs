//! Per-track analysis: config presets, the analysis pipeline, and its
//! result/error types.

use super::{AnalysisPlan, FeatureVector, CHROMA_MASK, FEATURE_COUNT};
use crate::audio::{downmix_and_resample_into, ResamplePlan};
use crate::{AudioReadError, AudioWindowSource};
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::sync::Arc;

/// Presets trade indexing time against feature stability and CPU cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisProfile {
    LowResource,
    Balanced,
    HighQuality,
}

#[derive(Clone, Debug)]
pub struct AnalysisConfig {
    pub target_sample_rate: u32,
    /// Target duration of each of the three sampled regions, in seconds.
    pub segment_seconds: f64,
    pub fft_size: usize,
    pub hop_size: usize,
    /// Frames below this absolute level are ignored for spectral descriptors.
    pub frame_gate_dbfs: f32,
    /// Frames more than this many dB below the loudest frame are ignored for
    /// spectral descriptors. This keeps a quiet intro from flattening the
    /// timbre statistics of an otherwise loud track.
    pub relative_gate_db: f32,
    /// Minimum normalized autocorrelation confidence before tempo is persisted.
    pub min_tempo_confidence: f32,
}

impl AnalysisConfig {
    pub fn for_profile(profile: AnalysisProfile) -> Self {
        match profile {
            AnalysisProfile::LowResource => Self {
                target_sample_rate: 8_000,
                segment_seconds: 4.0,
                fft_size: 1_024,
                hop_size: 512,
                frame_gate_dbfs: -72.0,
                relative_gate_db: 35.0,
                min_tempo_confidence: 0.18,
            },
            AnalysisProfile::Balanced => Self {
                target_sample_rate: 11_025,
                segment_seconds: 6.0,
                fft_size: 2_048,
                hop_size: 512,
                frame_gate_dbfs: -72.0,
                relative_gate_db: 35.0,
                min_tempo_confidence: 0.18,
            },
            AnalysisProfile::HighQuality => Self {
                target_sample_rate: 16_000,
                segment_seconds: 6.5,
                fft_size: 2_048,
                hop_size: 512,
                frame_gate_dbfs: -72.0,
                relative_gate_db: 35.0,
                min_tempo_confidence: 0.18,
            },
        }
    }

    fn validate(&self) -> Result<(), AnalysisError> {
        if self.target_sample_rate < 8_000 || self.target_sample_rate > 48_000 {
            return Err(AnalysisError::InvalidConfig(
                "target sample rate must be between 8000 and 48000 Hz".into(),
            ));
        }
        if !self.segment_seconds.is_finite() || self.segment_seconds <= 0.0 {
            return Err(AnalysisError::InvalidConfig(
                "segment duration must be a finite positive number".into(),
            ));
        }
        if self.fft_size < 512 || self.fft_size > 8_192 || !self.fft_size.is_power_of_two() {
            return Err(AnalysisError::InvalidConfig(
                "FFT size must be a power of two between 512 and 8192".into(),
            ));
        }
        if self.segment_seconds > 10.0 {
            return Err(AnalysisError::InvalidConfig(
                "segment duration must not exceed 10 seconds per region".into(),
            ));
        }
        if self.hop_size < self.fft_size / 4 || self.hop_size > self.fft_size {
            return Err(AnalysisError::InvalidConfig(
                "hop size must be in fft_size/4..=fft_size to bound frame cost".into(),
            ));
        }
        if !self.frame_gate_dbfs.is_finite() || !(-120.0..=-20.0).contains(&self.frame_gate_dbfs) {
            return Err(AnalysisError::InvalidConfig(
                "frame gate must be a finite value between -120 and -20 dBFS".into(),
            ));
        }
        if !self.relative_gate_db.is_finite() || !(6.0..=60.0).contains(&self.relative_gate_db) {
            return Err(AnalysisError::InvalidConfig(
                "relative gate must be between 6 and 60 dB".into(),
            ));
        }
        if !self.min_tempo_confidence.is_finite()
            || !(0.0..=1.0).contains(&self.min_tempo_confidence)
        {
            return Err(AnalysisError::InvalidConfig(
                "minimum tempo confidence must be between 0 and 1".into(),
            ));
        }
        Ok(())
    }
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self::for_profile(AnalysisProfile::Balanced)
    }
}

#[derive(Clone, Debug)]
pub struct AnalysisResult {
    /// The 20-dimensional vector persisted by the host.
    pub features: FeatureVector,
    /// Number of regions that decoded and produced usable features.
    pub windows_analyzed: u8,
    /// Number of regions that failed to decode or analyze. Partial failure is
    /// non-fatal as long as at least one region produced usable audio.
    pub windows_failed: u8,
    /// Sample rate used for the feature analysis.
    pub target_sample_rate: u32,
    /// Seconds of audio actually analyzed after resampling.
    pub sampled_seconds: f32,
    /// Confidence of the combined tempo estimate in `[0, 1]`.
    pub tempo_confidence: f32,
    /// Estimated tuning offset in cents; positive means the recording is sharp.
    pub tuning_cents: f32,
}

#[derive(Debug)]
pub enum AnalysisError {
    InvalidConfig(String),
    InvalidDuration,
    EmptyTrack,
    Source(AudioReadError),
    NoUsableAudio,
}

impl Display for AnalysisError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid analysis config: {message}"),
            Self::InvalidDuration => f.write_str("audio source duration is unknown or invalid"),
            Self::EmptyTrack => f.write_str("audio source contains no samples"),
            Self::Source(error) => write!(f, "audio source error: {error}"),
            Self::NoUsableAudio => f.write_str("no usable audio energy found in sampled windows"),
        }
    }
}

impl Error for AnalysisError {}

impl From<AudioReadError> for AnalysisError {
    fn from(value: AudioReadError) -> Self {
        Self::Source(value)
    }
}

/// Decode only three regions (start, middle, end), resample them, and calculate
/// the 20-dimensional representation. The method is synchronous and creates no
/// threads: schedule it on the host application's low-priority worker.
///
/// A failed region does not discard the other two. If every region fails, the
/// last decoder error is returned; if regions decode but contain no usable
/// energy, `NoUsableAudio` is returned.
pub fn analyze_track<S: AudioWindowSource>(
    source: &mut S,
    config: &AnalysisConfig,
) -> Result<AnalysisResult, AnalysisError> {
    config.validate()?;
    let duration = source.duration_seconds();
    if !duration.is_finite() || duration <= 0.0 {
        return Err(AnalysisError::InvalidDuration);
    }

    // For tracks shorter than three nominal windows, shrink each segment so the
    // three samples cover the full track instead of overlapping excessively.
    let window_seconds = config.segment_seconds.min(duration / 3.0);
    let max_start = (duration - window_seconds).max(0.0);
    let starts = [0.0, max_start / 2.0, max_start];
    let mut plan = AnalysisPlan::new(config);
    let mut sum = [0.0_f64; FEATURE_COUNT];
    let mut dimension_weights = [0.0_f64; FEATURE_COUNT];
    let mut counts = [0_u8; FEATURE_COUNT];
    let mut tempo_candidates: Vec<(f32, f32)> = Vec::with_capacity(3);
    let mut tuning_sum = 0.0_f64;
    let mut tuning_weight = 0.0_f64;
    let mut windows_analyzed = 0_u8;
    let mut windows_failed = 0_u8;
    let mut sampled_seconds = 0.0_f64;
    let mut received_any_samples = false;
    let mut last_error: Option<AudioReadError> = None;
    let mut resample_cache: Option<Arc<ResamplePlan>> = None;
    let mut mono = Vec::new();
    let mut resampled = Vec::new();

    for start in starts {
        let remaining = (duration - start).max(0.0);
        let requested_duration = window_seconds.min(remaining);
        if requested_duration <= 0.0 {
            continue;
        }
        let pcm = match source.read_window(start, requested_duration) {
            Ok(pcm) => pcm,
            Err(error) => {
                windows_failed = windows_failed.saturating_add(1);
                last_error = Some(error);
                continue;
            }
        };
        if let Err(error) = downmix_and_resample_into(
            &pcm,
            config.target_sample_rate,
            &mut resample_cache,
            &mut mono,
            &mut resampled,
        ) {
            windows_failed = windows_failed.saturating_add(1);
            last_error = Some(error);
            continue;
        }
        if resampled.is_empty() {
            continue;
        }
        received_any_samples = true;
        let actual_seconds = resampled.len() as f64 / config.target_sample_rate as f64;
        let Some(window_features) = plan.extract(&resampled) else {
            windows_failed = windows_failed.saturating_add(1);
            continue;
        };
        windows_analyzed = windows_analyzed.saturating_add(1);
        sampled_seconds += actual_seconds.min(requested_duration);
        if window_features.tempo_confidence >= config.min_tempo_confidence {
            tempo_candidates.push((window_features.tempo_bpm, window_features.tempo_confidence));
        }
        tuning_sum += window_features.tuning_cents as f64 * window_features.chroma_weight as f64;
        tuning_weight += window_features.chroma_weight as f64;

        for i in 0..FEATURE_COUNT {
            if i == 7 {
                continue;
            }
            if window_features.vector.is_valid(i) {
                let weight = 1.0;
                sum[i] += window_features.vector.values[i] as f64 * weight;
                dimension_weights[i] += weight;
                counts[i] = counts[i].saturating_add(1);
            }
        }
    }

    if windows_analyzed == 0 {
        return Err(match last_error {
            Some(error) => AnalysisError::Source(error),
            None if received_any_samples => AnalysisError::NoUsableAudio,
            None => AnalysisError::EmptyTrack,
        });
    }

    let mut values = [0.0_f32; FEATURE_COUNT];
    let mut valid_mask = 0_u32;
    for i in 0..FEATURE_COUNT {
        if i == 7 {
            continue;
        }
        if counts[i] > 0 {
            let denominator = dimension_weights[i].max(f64::EPSILON);
            values[i] = (sum[i] / denominator).clamp(0.0, 1.0) as f32;
            valid_mask |= 1_u32 << i;
        }
    }

    let (tempo_bpm, tempo_confidence) = combine_tempos(&tempo_candidates);
    if tempo_confidence >= config.min_tempo_confidence {
        values[7] = ((tempo_bpm - 50.0) / 150.0).clamp(0.0, 1.0);
        valid_mask |= 1_u32 << 7;
    }

    // Re-normalize chroma after averaging segment-level chroma distributions.
    let chroma_sum: f32 = values[8..20].iter().sum();
    if chroma_sum > 1.0e-8 {
        for value in &mut values[8..20] {
            *value /= chroma_sum;
        }
    } else {
        valid_mask &= !CHROMA_MASK;
    }

    Ok(AnalysisResult {
        features: FeatureVector::new(values, valid_mask),
        windows_analyzed,
        windows_failed,
        target_sample_rate: config.target_sample_rate,
        sampled_seconds: sampled_seconds as f32,
        tempo_confidence,
        tuning_cents: if tuning_weight > 0.0 {
            (tuning_sum / tuning_weight) as f32
        } else {
            0.0
        },
    })
}

fn combine_tempos(candidates: &[(f32, f32)]) -> (f32, f32) {
    let Some((reference, best_confidence)) = candidates
        .iter()
        .copied()
        .filter(|(bpm, confidence)| bpm.is_finite() && confidence.is_finite())
        .max_by(|left, right| left.1.total_cmp(&right.1))
    else {
        return (0.0, 0.0);
    };
    if reference <= 0.0 || best_confidence <= 0.0 {
        return (0.0, 0.0);
    }

    // Tempo octaves are ambiguous. Fold every candidate toward the most
    // confident window, then average only estimates that agree after folding.
    let mut weighted_sum = 0.0_f64;
    let mut weight_sum = 0.0_f64;
    for (bpm, confidence) in candidates.iter().copied() {
        if !bpm.is_finite() || !confidence.is_finite() || confidence <= 0.0 {
            continue;
        }
        let mut folded = bpm;
        while folded < reference * 0.75 {
            folded *= 2.0;
        }
        while folded > reference * 1.34 {
            folded *= 0.5;
        }
        if (folded / reference - 1.0).abs() <= 0.05 {
            weighted_sum += folded as f64 * confidence as f64;
            weight_sum += confidence as f64;
        }
    }
    if weight_sum <= f64::EPSILON {
        return (reference, best_confidence);
    }
    let bpm = (weighted_sum / weight_sum) as f32;
    (bpm.clamp(50.0, 200.0), best_confidence)
}
