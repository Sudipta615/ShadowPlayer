//! The serialised feature-vector format: schema constants, the vector
//! type, and its byte codec.

use std::error::Error;
use std::fmt::{Display, Formatter};

pub const FEATURE_COUNT: usize = 20;
pub const SERIALIZED_FEATURE_LEN: usize = 4 + 4 + FEATURE_COUNT * 4;
/// Bump this when feature semantics change. Cached vectors from another schema
/// must be discarded and recomputed.
pub const FEATURE_SCHEMA_VERSION: u32 = 2;
const FEATURE_MAGIC: [u8; 4] = *b"SRF2";

pub const FEATURE_NAMES: [&str; FEATURE_COUNT] = [
    "loudness",
    "dynamic_range",
    "spectral_centroid",
    "spectral_rolloff_85",
    "spectral_flatness",
    "spectral_flux",
    "low_frequency_ratio",
    "tempo_bpm_scaled",
    "chroma_c",
    "chroma_c_sharp",
    "chroma_d",
    "chroma_d_sharp",
    "chroma_e",
    "chroma_f",
    "chroma_f_sharp",
    "chroma_g",
    "chroma_g_sharp",
    "chroma_a",
    "chroma_a_sharp",
    "chroma_b",
];

/// Default weighted-distance importance. The values are relative weights and
/// are renormalized over dimensions available in both tracks.
pub const FEATURE_WEIGHTS: [f32; FEATURE_COUNT] = [
    0.04, 0.06, 0.12, 0.10, 0.09, 0.10, 0.12, 0.11, 0.0216667, 0.0216667, 0.0216667, 0.0216667,
    0.0216667, 0.0216667, 0.0216667, 0.0216667, 0.0216667, 0.0216667, 0.0216667, 0.0216667,
];

const ALL_FEATURES_MASK: u32 = (1_u32 << FEATURE_COUNT) - 1;
pub(super) const CHROMA_MASK: u32 = ((1_u32 << 12) - 1) << 8;
pub(super) const CHROMA_LOW_HZ: f32 = 55.0;
pub(super) const CHROMA_HIGH_HZ: f32 = 2_000.0;

/// One normalized 20-dimensional track representation. Values are in [0, 1].
/// `valid_mask` marks dimensions supported by the analyzed audio; absent tempo
/// or near-silent chroma dimensions are ignored instead of interpreted as zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeatureVector {
    pub values: [f32; FEATURE_COUNT],
    pub valid_mask: u32,
}

impl FeatureVector {
    pub fn new(values: [f32; FEATURE_COUNT], valid_mask: u32) -> Self {
        let valid_mask = valid_mask & ALL_FEATURES_MASK;
        let mut clean = values;
        for (index, value) in clean.iter_mut().enumerate() {
            if valid_mask & (1_u32 << index) == 0 || !value.is_finite() {
                *value = 0.0;
            } else {
                *value = value.clamp(0.0, 1.0);
            }
        }
        Self {
            values: clean,
            valid_mask,
        }
    }

    pub fn empty() -> Self {
        Self {
            values: [0.0; FEATURE_COUNT],
            valid_mask: 0,
        }
    }

    #[inline]
    pub fn is_valid(&self, index: usize) -> bool {
        index < FEATURE_COUNT && (self.valid_mask & (1_u32 << index)) != 0
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.valid_mask == 0
    }

    #[inline]
    pub fn valid_count(&self) -> u32 {
        self.valid_mask.count_ones()
    }

    pub fn to_bytes(&self) -> [u8; SERIALIZED_FEATURE_LEN] {
        let mut bytes = [0_u8; SERIALIZED_FEATURE_LEN];
        bytes[0..4].copy_from_slice(&FEATURE_MAGIC);
        bytes[4..8].copy_from_slice(&self.valid_mask.to_le_bytes());
        for (index, value) in self.values.iter().enumerate() {
            let offset = 8 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FeatureCodecError> {
        if bytes.len() != SERIALIZED_FEATURE_LEN {
            return Err(FeatureCodecError::InvalidLength {
                expected: SERIALIZED_FEATURE_LEN,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != FEATURE_MAGIC {
            return Err(FeatureCodecError::UnknownFormat);
        }
        let valid_mask = u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| {
            FeatureCodecError::InvalidLength {
                expected: SERIALIZED_FEATURE_LEN,
                actual: bytes.len(),
            }
        })?);
        if valid_mask & !ALL_FEATURES_MASK != 0 {
            return Err(FeatureCodecError::InvalidMask);
        }
        let mut values = [0.0_f32; FEATURE_COUNT];
        for (index, value) in values.iter_mut().enumerate() {
            let offset = 8 + index * 4;
            *value = f32::from_le_bytes(bytes[offset..offset + 4].try_into().map_err(|_| {
                FeatureCodecError::InvalidLength {
                    expected: SERIALIZED_FEATURE_LEN,
                    actual: bytes.len(),
                }
            })?);
            if !value.is_finite() {
                return Err(FeatureCodecError::NonFiniteValue { index });
            }
            if !(0.0..=1.0).contains(value) {
                return Err(FeatureCodecError::OutOfRangeValue { index });
            }
        }
        Ok(Self::new(values, valid_mask))
    }

    /// Similarity in [0, 1] using weighted RMS distance across shared valid dimensions.
    pub fn similarity(&self, other: &Self) -> Option<f32> {
        let mut weighted_sq = 0.0_f32;
        let mut weight_sum = 0.0_f32;
        for (i, weight) in FEATURE_WEIGHTS.iter().enumerate() {
            if self.is_valid(i) && other.is_valid(i) {
                let delta = self.values[i] - other.values[i];
                weighted_sq += *weight * delta * delta;
                weight_sum += *weight;
            }
        }
        if weight_sum <= f32::EPSILON {
            return None;
        }
        Some((1.0 - (weighted_sq / weight_sum).sqrt()).clamp(0.0, 1.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FeatureCodecError {
    InvalidLength { expected: usize, actual: usize },
    UnknownFormat,
    InvalidMask,
    NonFiniteValue { index: usize },
    OutOfRangeValue { index: usize },
}

impl Display for FeatureCodecError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} feature bytes, got {actual}")
            }
            Self::UnknownFormat => f.write_str("unknown feature-vector format/version"),
            Self::InvalidMask => f.write_str("feature vector contains unknown valid-mask bits"),
            Self::NonFiniteValue { index } => write!(f, "feature {index} is not finite"),
            Self::OutOfRangeValue { index } => write!(f, "feature {index} is outside [0, 1]"),
        }
    }
}

impl Error for FeatureCodecError {}
