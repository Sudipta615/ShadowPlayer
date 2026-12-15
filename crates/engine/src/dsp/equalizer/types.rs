//! Parametric equaliser — configurable multi-band EQ with smooth parameter transitions

use crate::buffer::MAX_CHANNELS;
use crate::dsp::biquad::{BiquadState, FilterType, SmoothedBiquad};

/// Number of per-channel filters a band carries beyond the front L/R pair
/// ([`EqBand::filter_left`] / [`EqBand::filter_right`]).
pub(crate) const EXTRA_CHANNEL_FILTERS: usize = MAX_CHANNELS - 2;

/// Fresh per-extra-channel filters for a new band. Preallocated at
/// construction so the multichannel path never allocates: every band owns
/// one smoothed biquad per channel up to [`MAX_CHANNELS`].
pub(crate) fn default_extra_filters() -> Vec<SmoothedBiquad<f64>> {
    (0..EXTRA_CHANNEL_FILTERS)
        .map(|_| SmoothedBiquad::new())
        .collect()
}

/// Maximum number of EQ bands (supports up to 64 bands for full AutoEQ and 1/6 octave curves)
pub const MAX_EQ_BANDS: usize = 64;

/// Number of default EQ bands
pub const NUM_EQ_BANDS: usize = 10;

/// The `q` a **shelving** filter needs to be maximally flat.
///
/// A shelf's `q` is not a bandwidth: it is the resonance of the transition
/// into the shelf. The RBJ cookbook defines the shelf slope `S` and
/// `q = 1/√2` is `S = 1`, the only slope that reaches the shelf gain
/// monotonically — it approaches the plateau from below and never crosses it.
///
/// Any larger value buys a resonant overshoot and a matching undershoot on
/// the far side of the corner. That is not a shelf the user asked for: a
/// `+12 dB` low-shelf at `q = 1.414` measures `+14.2 dB` near the corner and
/// `−2.3 dB` an octave up, so the slider and the audible curve disagree.
/// `q = 0.707` is the convention every reference implementation uses for a
/// shelf (AutoEq writes `Q 0.70` for its `LSC`/`HSC` bands), and it is what
/// this engine uses wherever a shelf is designed.
pub const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// EQ filter type for each band
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum EqFilterType {
    #[default]
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
    Bandpass,
    Notch,
    AllPass,
}

impl EqFilterType {
    /// Map to the biquad FilterType
    pub fn to_filter_type(&self) -> FilterType {
        match self {
            Self::Peaking => FilterType::Peaking,
            Self::LowShelf => FilterType::Lowshelf,
            Self::HighShelf => FilterType::Highshelf,
            Self::LowPass => FilterType::Lowpass,
            Self::HighPass => FilterType::Highpass,
            Self::Bandpass => FilterType::Bandpass,
            Self::Notch => FilterType::Notch,
            Self::AllPass => FilterType::Allpass,
        }
    }
}

/// Two filter-type enums exist on purpose: `config::FilterType` is the
/// serialized spelling (`"lowshelf"`), while this crate's [`FilterType`] is
/// the DSP-internal one (`Lowshelf`). This `From` is the single place that
/// mapping lives, so a new variant cannot be added to one and forgotten in
/// the other.
impl From<config::FilterType> for EqFilterType {
    fn from(f: config::FilterType) -> Self {
        match f {
            config::FilterType::Peaking => Self::Peaking,
            config::FilterType::LowShelf => Self::LowShelf,
            config::FilterType::HighShelf => Self::HighShelf,
            config::FilterType::LowPass => Self::LowPass,
            config::FilterType::HighPass => Self::HighPass,
            config::FilterType::Notch => Self::Notch,
            config::FilterType::Bandpass => Self::Bandpass,
            config::FilterType::AllPass => Self::AllPass,
        }
    }
}

/// Reverse of [`From<config::FilterType> for EqFilterType`], so a runtime
/// parameter set can be mirrored back into a config file without hand-mapping
/// every variant.
impl From<EqFilterType> for config::FilterType {
    fn from(f: EqFilterType) -> Self {
        match f {
            EqFilterType::Peaking => Self::Peaking,
            EqFilterType::LowShelf => Self::LowShelf,
            EqFilterType::HighShelf => Self::HighShelf,
            EqFilterType::LowPass => Self::LowPass,
            EqFilterType::HighPass => Self::HighPass,
            EqFilterType::Notch => Self::Notch,
            EqFilterType::Bandpass => Self::Bandpass,
            EqFilterType::AllPass => Self::AllPass,
        }
    }
}

/// Parameters for a single EQ band
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqBandParams {
    /// Centre/cutoff frequency in Hz
    pub frequency: f32,
    /// Gain in dB (for shelving/peaking)
    pub gain_db: f32,
    /// Quality factor (bandwidth)
    pub q: f32,
    /// Filter type
    pub filter_type: EqFilterType,
    /// Whether this band is enabled
    pub enabled: bool,
}

impl Default for EqBandParams {
    fn default() -> Self {
        Self {
            frequency: 1000.0,
            gain_db: 0.0,
            q: 1.0,
            filter_type: EqFilterType::Peaking,
            enabled: false,
        }
    }
}

impl EqBandParams {
    /// Create a peaking EQ band
    pub fn peaking(frequency: f32, gain_db: f32, q: f32) -> Self {
        Self {
            frequency,
            gain_db,
            q,
            filter_type: EqFilterType::Peaking,
            enabled: true,
        }
    }

    /// Create a low-shelf band
    pub fn lowshelf(frequency: f32, gain_db: f32, q: f32) -> Self {
        Self {
            frequency,
            gain_db,
            q,
            filter_type: EqFilterType::LowShelf,
            enabled: true,
        }
    }

    /// Create a high-shelf band
    pub fn highshelf(frequency: f32, gain_db: f32, q: f32) -> Self {
        Self {
            frequency,
            gain_db,
            q,
            filter_type: EqFilterType::HighShelf,
            enabled: true,
        }
    }
}

/// A single EQ band using a smoothed biquad filter (stereo pair)
///
/// The front pair keeps its historical `filter_left`/`filter_right` fields
/// so the stereo path stays bit-identical; channels 2..MAX_CHANNELS carry
/// one extra filter each in `extra_filters`, constructed (and retargeted)
/// alongside the pair so a >2-channel stream runs the same curve on every
/// channel. Each extra filter uses slot 0 of its own `SmoothedBiquad`.
#[derive(Debug, Clone)]
pub(crate) struct EqBand {
    pub(crate) params: EqBandParams,
    pub(crate) filter_left: SmoothedBiquad<f64>,
    pub(crate) filter_right: SmoothedBiquad<f64>,
    pub(crate) extra_filters: Vec<SmoothedBiquad<f64>>,
}

impl EqBand {
    pub(crate) fn new() -> Self {
        Self {
            params: EqBandParams::default(),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: default_extra_filters(),
        }
    }

    /// The filter instance serving channel `ch` (0 = left, 1 = right,
    /// ≥2 = `extra_filters[ch - 2]`). Indices past the preallocated bank
    /// fall back to the left filter — unreachable while callers clamp to
    /// [`MAX_CHANNELS`], and safer than panicking on the audio thread.
    pub(crate) fn filter_mut(&mut self, ch: usize) -> &mut SmoothedBiquad<f64> {
        match ch {
            0 => &mut self.filter_left,
            1 => &mut self.filter_right,
            _ => {
                let idx = ch - 2;
                if idx < self.extra_filters.len() {
                    &mut self.extra_filters[idx]
                } else {
                    &mut self.filter_left
                }
            }
        }
    }

    pub(crate) fn update_coefficients(&mut self, sample_rate: f32) {
        // Retarget every channel's filter identically, extras included, so
        // a >2-channel stream hears the same curve on every channel.
        let (gain_db, filter_type) = if self.params.enabled {
            (
                self.params.gain_db,
                self.params.filter_type.to_filter_type(),
            )
        } else {
            // Disabled bands must transition to true flat unity pass-through.
            // Targeting FilterType::Peaking at 0.0 dB guarantees H(z) = 1.0,
            // whereas Lowpass/Highpass/Notch with 0.0 dB gain would still filter audio.
            (0.0, FilterType::Peaking)
        };
        let freq = self.params.frequency;
        let q = self.params.q;
        for filter in std::iter::once(&mut self.filter_left)
            .chain(std::iter::once(&mut self.filter_right))
            .chain(self.extra_filters.iter_mut())
        {
            filter.set_sample_rate(sample_rate);
            filter.set_target_params(freq, gain_db, q, filter_type);
        }
    }

    /// Process a stereo sample pair in native f64 precision.
    ///
    /// This is the single band cascade step; `ParametricEq` routes both the
    /// f32 and f64 paths through here so a band never converts precision on
    /// its own (see the struct-level precision note).
    #[inline]
    pub(crate) fn process_f64(&mut self, left: f64, right: f64) -> (f64, f64) {
        if !self.params.enabled && self.filter_left.is_settled() && self.filter_right.is_settled() {
            return (left, right);
        }
        if self.filter_left.is_settled() && self.filter_right.is_settled() {
            let (state_l, coeffs) = self.filter_left.settled_parts_mut(0);
            let state_r = self.filter_right.state_mut(1);
            BiquadState::process_stereo(state_l, state_r, left, right, coeffs)
        } else {
            let out_l = self.filter_left.process_sample(0, left);
            let out_r = self.filter_right.process_sample(1, right);
            self.filter_left.advance_smoothing();
            self.filter_right.advance_smoothing();
            (out_l, out_r)
        }
    }

    /// Process a block of stereo frames in place in native f64 precision.
    #[inline]
    pub(crate) fn process_block_f64(&mut self, left: &mut [f64], right: &mut [f64]) {
        if !self.params.enabled && self.filter_left.is_settled() && self.filter_right.is_settled() {
            return;
        }
        let n = left.len().min(right.len());
        if self.filter_left.is_settled() && self.filter_right.is_settled() {
            let (state_l, coeffs) = self.filter_left.settled_parts_mut(0);
            let state_r = self.filter_right.state_mut(1);
            BiquadState::process_stereo_block(
                state_l,
                state_r,
                &mut left[..n],
                &mut right[..n],
                coeffs,
            );
        } else {
            for i in 0..n {
                let (ol, or_) = self.process_f64(left[i], right[i]);
                left[i] = ol;
                right[i] = or_;
            }
        }
    }

    /// Process one sample of channel `ch` in native f64 precision — the
    /// per-channel twin of [`Self::process_f64`] for channels beyond the
    /// front pair (and for the multichannel frame path generally).
    #[inline]
    pub(crate) fn process_plane_f64(&mut self, ch: usize, sample: f64) -> f64 {
        let enabled = self.params.enabled;
        let filter = self.filter_mut(ch);
        if !enabled && filter.is_settled() {
            return sample;
        }
        if filter.is_settled() {
            let (state, coeffs) = filter.settled_parts_mut(0);
            state.process(sample, coeffs)
        } else {
            let out = filter.process_sample(0, sample);
            filter.advance_smoothing();
            out
        }
    }

    /// Process one channel plane through this band in place (f64).
    ///
    /// Mirrors [`Self::process_block_f64`] for a single channel: the settled
    /// fast path runs the shared-coefficient kernel over the plane with this
    /// channel's own state; a smoothing band falls back to the per-sample
    /// path so its ramp advances exactly once per sample.
    #[inline]
    pub(crate) fn process_plane_block_f64(&mut self, ch: usize, plane: &mut [f64]) {
        let enabled = self.params.enabled;
        let filter = self.filter_mut(ch);
        if !enabled && filter.is_settled() {
            return;
        }
        if filter.is_settled() {
            let (state, coeffs) = filter.settled_parts_mut(0);
            for sample in plane.iter_mut() {
                let out = state.process(*sample, coeffs);
                *sample = out;
            }
        } else {
            for sample in plane.iter_mut() {
                let out = filter.process_sample(0, *sample);
                filter.advance_smoothing();
                *sample = out;
            }
        }
    }

    /// What this band's `q` means — see [`crate::dsp::filter_design::BandwidthMode`].
    #[inline]
    pub(crate) fn set_bandwidth_mode(&mut self, mode: crate::dsp::filter_design::BandwidthMode) {
        self.filter_left.set_bandwidth_mode(mode);
        self.filter_right.set_bandwidth_mode(mode);
        for filter in &mut self.extra_filters {
            filter.set_bandwidth_mode(mode);
        }
    }

    pub(crate) fn reset(&mut self) {
        self.filter_left.reset();
        self.filter_right.reset();
        for filter in &mut self.extra_filters {
            filter.reset();
        }
    }
}
