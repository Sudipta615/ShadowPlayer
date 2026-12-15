//! Three-band multiband compressor with playback-oriented detector features.
//!
//! ## Structure vs character
//!
//! The DSP layer is deliberately **neutral**: the crossover structure
//! (Linkwitz-Riley 4th order at 250 Hz / 4 kHz) is pure signal processing, and
//! the default band parameters are transparent (ratio 1:1 → no gain
//! reduction). Sonic "character" presets (thump catching, peak taming, …)
//! belong in the UI layer as parameter presets — they are not baked into the
//! processor.
//!
//! ## Detector features
//!
//! - **Stereo-linked detection** (default on): the band computes independent
//!   L/R envelopes but derives a single gain from the louder channel and
//!   applies it to both. This keeps a centered bass or transient from
//!   shifting the stereo image.
//! - **Optional RMS detection**: a windowed (leaky-integrator) RMS envelope
//!   instead of the instantaneous peak follower. RMS reacts to program level
//!   rather than transients.
//! - **Soft knee**: a quadratic transition region around the threshold so
//!   compression fades in instead of switching abruptly.
//! - Peak detection with attack/release smoothing as the default, matching
//!   classic single-band behaviour.

use super::biquad::{BiquadCoeffs, BiquadState};
use config::CompressorDetector;

/// One band of the multiband compressor.
struct BandCompressor {
    threshold_db_cached: f32,
    ratio: f32,
    /// Cached slope `1 - 1/R` to avoid division per sample in `gain_for_envelope`.
    slope: f64,
    attack_ms: f32,
    release_ms: f32,
    attack_coeff: f32,
    release_coeff: f32,
    makeup_gain: f32, // linear
    /// Soft-knee width in dB (0 = hard knee).
    knee_db: f32,
    knee_half: f64,
    recip_two_knee: f64,
    /// Detection mode (Peak | Rms).
    detector: CompressorDetector,
    /// When true, L/R share one gain derived from the louder envelope.
    stereo_link: bool,
    /// Leaky-integrated mean-square values (RMS detector, per channel).
    rms_mean_sq_l: f32,
    rms_mean_sq_r: f32,
    /// RMS window coefficient (≈ 10 ms at typical rates).
    rms_coeff: f32,
    /// Smoothed envelopes (per channel).
    envelope_l: f32,
    envelope_r: f32,
    /// Envelopes for channels 2..MAX_CHANNELS (the >2-channel path).
    /// Fixed-size so the multichannel frame path stays allocation-free.
    envelope_extra: [f32; crate::buffer::MAX_CHANNELS - 2],
    /// RMS mean-square accumulators for channels 2..MAX_CHANNELS.
    rms_mean_sq_extra: [f32; crate::buffer::MAX_CHANNELS - 2],
}

impl BandCompressor {
    #[allow(clippy::too_many_arguments)]
    fn new(
        sample_rate: f32,
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
        knee_db: f32,
        detector: CompressorDetector,
        stereo_link: bool,
    ) -> Self {
        let sample_rate = sample_rate.max(1.0);
        let attack_ms = attack_ms.max(0.0001);
        let release_ms = release_ms.max(0.0001);
        let ratio = ratio.clamp(1.0, 100.0);
        let slope = 1.0 - 1.0 / (ratio as f64).max(1.0);
        let knee_val = knee_db.max(0.0) as f64;
        let knee_half = knee_val * 0.5;
        let recip_two_knee = if knee_val > 0.0 {
            1.0 / (2.0 * knee_val)
        } else {
            0.0
        };
        // RMS window ≈ 10 ms, independent of the attack/release times.
        let rms_window_secs = 0.010;
        Self {
            threshold_db_cached: threshold_db.max(-100.0),
            ratio,
            slope,
            attack_ms,
            release_ms,
            attack_coeff: (-1.0 / (attack_ms * 0.001 * sample_rate)).exp(),
            release_coeff: (-1.0 / (release_ms * 0.001 * sample_rate)).exp(),
            makeup_gain: 10.0_f32.powf(makeup_db / 20.0),
            knee_db: knee_val as f32,
            knee_half,
            recip_two_knee,
            detector,
            stereo_link,
            rms_mean_sq_l: 0.0,
            rms_mean_sq_r: 0.0,
            rms_coeff: 1.0 - (-1.0 / (rms_window_secs * sample_rate)).exp(),
            envelope_l: 0.0,
            envelope_r: 0.0,
            envelope_extra: [0.0; crate::buffer::MAX_CHANNELS - 2],
            rms_mean_sq_extra: [0.0; crate::buffer::MAX_CHANNELS - 2],
        }
    }

    /// Advance one channel's envelope detector and return the smoothed
    /// envelope (linear). The absolute input sample is `abs_sample`.
    #[inline]
    fn update_envelope(&mut self, ch: usize, abs_sample: f64) -> f64 {
        let (envelope, mean_sq) = if ch == 0 {
            (&mut self.envelope_l, &mut self.rms_mean_sq_l)
        } else if ch == 1 {
            (&mut self.envelope_r, &mut self.rms_mean_sq_r)
        } else {
            let idx = (ch - 2).min(self.envelope_extra.len() - 1);
            (
                &mut self.envelope_extra[idx],
                &mut self.rms_mean_sq_extra[idx],
            )
        };
        let env = *envelope as f64;
        let new_env = match self.detector {
            CompressorDetector::Peak => {
                let coeff = if abs_sample > env {
                    self.attack_coeff as f64
                } else {
                    self.release_coeff as f64
                };
                abs_sample + coeff * (env - abs_sample)
            }
            CompressorDetector::Rms => {
                // Leaky-integrated mean square, then sqrt → RMS level, then
                // attack/release smoothing on top (so attack/release still
                // govern how fast the gain moves).
                let ms = *mean_sq as f64;
                let new_ms = ms + self.rms_coeff as f64 * (abs_sample * abs_sample - ms);
                *mean_sq = new_ms as f32;
                let rms = new_ms.sqrt();
                let coeff = if rms > env {
                    self.attack_coeff as f64
                } else {
                    self.release_coeff as f64
                };
                rms + coeff * (env - rms)
            }
        };
        let new_env = if new_env < 1e-6 { 0.0 } else { new_env };
        *envelope = new_env as f32;
        new_env
    }

    /// Compute the linear gain multiplier for a given linear envelope level,
    /// applying the (soft-knee) threshold law and ratio.
    #[inline]
    fn gain_for_envelope(&self, env_linear: f64) -> f64 {
        if env_linear <= 0.0 {
            return 1.0;
        }
        let env_db = 20.0 * env_linear.log10().max(-100.0);
        let threshold_db = self.threshold_db_cached as f64;
        let slope = self.slope;
        if slope <= 0.0 {
            return 1.0;
        }

        let t = env_db - threshold_db;
        let reduction_db = if t < -self.knee_half {
            // Below the knee: no compression.
            0.0
        } else if self.knee_db > 0.0 && t < self.knee_half {
            // Quadratic soft-knee region, C1-continuous with both neighbours.
            let x = t + self.knee_half;
            (x * x) * self.recip_two_knee * slope
        } else {
            // Above the knee: full ratio.
            t * slope
        };

        let gain = 10.0_f64.powf(-reduction_db / 20.0);
        if gain.is_finite() {
            gain
        } else {
            1.0
        }
    }

    /// Process a stereo pair with per-band envelopes.
    #[inline]
    fn process_f64(&mut self, left: f64, right: f64) -> (f64, f64) {
        let env_l = self.update_envelope(0, left.abs());
        let env_r = self.update_envelope(1, right.abs());

        if self.stereo_link {
            // One gain from the louder channel, applied to both — preserves
            // the stereo image for centered bass/transients.
            let gain = self.gain_for_envelope(env_l.max(env_r));
            let g = gain * self.makeup_gain as f64;
            (left * g, right * g)
        } else {
            let gl = self.gain_for_envelope(env_l) * self.makeup_gain as f64;
            let gr = self.gain_for_envelope(env_r) * self.makeup_gain as f64;
            (left * gl, right * gr)
        }
    }

    /// Process one multichannel frame of a single band in place: every
    /// channel's envelope advances once, then the gain law applies —
    /// stereo-linked bands derive one gain from the loudest channel and
    /// apply it everywhere (the multichannel reading of the front-pair
    /// link); unlinked bands gain each channel from its own envelope.
    #[inline]
    fn process_frame_planes(&mut self, frame: &mut [f64]) {
        let channels = frame.len().min(crate::buffer::MAX_CHANNELS);
        let mut envs = [0.0f64; crate::buffer::MAX_CHANNELS];
        for ch in 0..channels {
            envs[ch] = self.update_envelope(ch, frame[ch].abs());
        }
        if self.stereo_link {
            let mut peak = 0.0f64;
            for &env in &envs[..channels] {
                peak = peak.max(env);
            }
            let g = self.gain_for_envelope(peak) * self.makeup_gain as f64;
            for sample in frame[..channels].iter_mut() {
                *sample *= g;
            }
        } else {
            for ch in 0..channels {
                let g = self.gain_for_envelope(envs[ch]) * self.makeup_gain as f64;
                frame[ch] *= g;
            }
        }
    }

    fn reset(&mut self) {
        self.envelope_l = 0.0;
        self.envelope_r = 0.0;
        self.rms_mean_sq_l = 0.0;
        self.rms_mean_sq_r = 0.0;
        self.envelope_extra = [0.0; crate::buffer::MAX_CHANNELS - 2];
        self.rms_mean_sq_extra = [0.0; crate::buffer::MAX_CHANNELS - 2];
    }
}

/// Linkwitz-Riley 4th order crossover (cascaded 2nd order Butterworth)
struct CrossoverFilter {
    lp1: BiquadState<f64>,
    lp2: BiquadState<f64>,
    hp1: BiquadState<f64>,
    hp2: BiquadState<f64>,
    lp_coeffs: BiquadCoeffs<f64>,
    hp_coeffs: BiquadCoeffs<f64>,
}

impl CrossoverFilter {
    fn new(sample_rate: f32, freq: f32) -> Self {
        Self {
            lp1: BiquadState::default(),
            lp2: BiquadState::default(),
            hp1: BiquadState::default(),
            hp2: BiquadState::default(),
            lp_coeffs: BiquadCoeffs::lowpass(sample_rate, freq, 0.707),
            hp_coeffs: BiquadCoeffs::highpass(sample_rate, freq, 0.707),
        }
    }

    #[inline]
    fn process_f64(&mut self, sample: f64) -> (f64, f64) {
        let mut low = self.lp1.process(sample, &self.lp_coeffs);
        low = self.lp2.process(low, &self.lp_coeffs);

        let mut high = self.hp1.process(sample, &self.hp_coeffs);
        high = self.hp2.process(high, &self.hp_coeffs);

        (low, high)
    }

    fn reset(&mut self) {
        self.lp1.reset();
        self.lp2.reset();
        self.hp1.reset();
        self.hp2.reset();
    }
}

pub struct MultibandCompressor {
    enabled: bool,
    #[allow(dead_code)]
    sample_rate: f32,

    // Crossovers
    xover_low_mid_l: CrossoverFilter,
    xover_low_mid_r: CrossoverFilter,
    xover_mid_high_l: CrossoverFilter,
    xover_mid_high_r: CrossoverFilter,

    // Phase alignment for Low band to match the Mid/High split's LR4 allpass shift
    allpass_mid_high_l: BiquadState<f64>,
    allpass_mid_high_r: BiquadState<f64>,
    allpass_mid_high_coeffs: BiquadCoeffs<f64>,

    // Compressors (stereo-linked by default: one shared gain per band)
    comp_low_l: BandCompressor,
    comp_low_r: BandCompressor,
    comp_mid_l: BandCompressor,
    comp_mid_r: BandCompressor,
    comp_high_l: BandCompressor,
    comp_high_r: BandCompressor,

    // Per-channel crossover/allpass state for channels 2..MAX_CHANNELS.
    // The `comp_*_l` BandCompressors already carry those channels'
    // envelopes (see `envelope_extra`); these banks carry their splits.
    xover_low_mid_extra: Vec<CrossoverFilter>,
    xover_mid_high_extra: Vec<CrossoverFilter>,
    allpass_mid_high_extra: Vec<BiquadState<f64>>,

    /// Mirror of the user-facing band parameters, indexed `0 = Low`,
    /// `1 = Mid`, `2 = High`.
    ///
    /// See [`MultibandCompressor::band_settings`] for why this exists rather
    /// than reading the [`BandCompressor`]s back.
    band_user_params: [BandSettings; NUM_BANDS],
}

/// A multiband compressor band's user-facing settings, as the host set them.
///
/// Mirrors the payload of `EngineCommand::SetCompressorBandParams` plus the
/// detector features from `EngineCommand::SetCompressorBandFeatures`, so a
/// host can round-trip a settings snapshot without losing information.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandSettings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_gain_db: f32,
    /// Soft-knee width in dB (0 = hard knee).
    pub knee_db: f32,
    pub detector: CompressorDetector,
    pub stereo_link: bool,
}

/// Number of compressor bands: Low / Mid / High.
pub const NUM_BANDS: usize = 3;

impl Default for BandSettings {
    fn default() -> Self {
        // Matches `neutral_band`'s coefficients, expressed in the units the
        // host supplies, so a fresh compressor reads back as neutral.
        Self {
            threshold_db: -6.0,
            ratio: 1.0,
            attack_ms: 5.0,
            release_ms: 100.0,
            makeup_gain_db: 0.0,
            knee_db: 6.0,
            detector: CompressorDetector::Peak,
            stereo_link: true,
        }
    }
}

/// Neutral band parameters — transparent by default (ratio 1:1, no makeup).
/// Sonic character is a UI-level preset concern, not a DSP default.
fn neutral_band(sample_rate: f32) -> (BandCompressor, BandCompressor) {
    (
        BandCompressor::new(
            sample_rate,
            -6.0,
            1.0,
            5.0,
            100.0,
            0.0,
            6.0,
            CompressorDetector::Peak,
            true,
        ),
        BandCompressor::new(
            sample_rate,
            -6.0,
            1.0,
            5.0,
            100.0,
            0.0,
            6.0,
            CompressorDetector::Peak,
            true,
        ),
    )
}

impl MultibandCompressor {
    pub fn new(sample_rate: f32) -> Self {
        let freq_low_mid = 250.0;
        let freq_mid_high = 4000.0;

        let (comp_low_l, comp_low_r) = neutral_band(sample_rate);
        let (comp_mid_l, comp_mid_r) = neutral_band(sample_rate);
        let (comp_high_l, comp_high_r) = neutral_band(sample_rate);

        Self {
            enabled: false,
            sample_rate,

            xover_low_mid_l: CrossoverFilter::new(sample_rate, freq_low_mid),
            xover_low_mid_r: CrossoverFilter::new(sample_rate, freq_low_mid),
            xover_mid_high_l: CrossoverFilter::new(sample_rate, freq_mid_high),
            xover_mid_high_r: CrossoverFilter::new(sample_rate, freq_mid_high),

            allpass_mid_high_l: BiquadState::default(),
            allpass_mid_high_r: BiquadState::default(),
            allpass_mid_high_coeffs: BiquadCoeffs::allpass(
                sample_rate,
                freq_mid_high,
                std::f32::consts::FRAC_1_SQRT_2,
            ),

            comp_low_l,
            comp_low_r,
            comp_mid_l,
            comp_mid_r,
            comp_high_l,
            comp_high_r,

            xover_low_mid_extra: (0..crate::buffer::MAX_CHANNELS - 2)
                .map(|_| CrossoverFilter::new(sample_rate, freq_low_mid))
                .collect(),
            xover_mid_high_extra: (0..crate::buffer::MAX_CHANNELS - 2)
                .map(|_| CrossoverFilter::new(sample_rate, freq_mid_high))
                .collect(),
            allpass_mid_high_extra: (0..crate::buffer::MAX_CHANNELS - 2)
                .map(|_| BiquadState::default())
                .collect(),

            band_user_params: [BandSettings::default(); NUM_BANDS],
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if !enabled {
                self.reset();
            }
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        // Preserve user-configured band parameters across sample rate changes.

        let enabled = self.enabled;

        // Snapshot the current band parameters using directly stored attack/release ms
        // to avoid numerical inversion drift.
        let snapshot =
            |comp: &BandCompressor| -> (f32, f32, f32, f32, f32, f32, CompressorDetector, bool) {
                (
                    comp.threshold_db_cached,
                    comp.ratio,
                    comp.attack_ms,
                    comp.release_ms,
                    20.0 * comp.makeup_gain.log10(),
                    comp.knee_db,
                    comp.detector,
                    comp.stereo_link,
                )
            };

        let low_params = snapshot(&self.comp_low_l);
        let mid_params = snapshot(&self.comp_mid_l);
        let high_params = snapshot(&self.comp_high_l);

        // Rebuild at the new sample rate with default band params, then
        // re-apply the snapshotted user params.
        *self = Self::new(sample_rate);
        self.enabled = enabled;
        self.set_band_params(
            0,
            low_params.0,
            low_params.1,
            low_params.2,
            low_params.3,
            low_params.4,
        );
        self.set_band_features(0, low_params.5, low_params.6, low_params.7);
        self.set_band_params(
            1,
            mid_params.0,
            mid_params.1,
            mid_params.2,
            mid_params.3,
            mid_params.4,
        );
        self.set_band_features(1, mid_params.5, mid_params.6, mid_params.7);
        self.set_band_params(
            2,
            high_params.0,
            high_params.1,
            high_params.2,
            high_params.3,
            high_params.4,
        );
        self.set_band_features(2, high_params.5, high_params.6, high_params.7);
    }

    /// Set the core band parameters (threshold, ratio, times, makeup).
    ///
    /// Feature settings (soft knee, detector mode, stereo link) are preserved
    /// from the band's current state, so existing callers keep their behaviour.
    pub fn set_band_params(
        &mut self,
        band: usize,
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_gain_db: f32,
    ) {
        let (comp_l, comp_r) = match band {
            0 => (&mut self.comp_low_l, &mut self.comp_low_r),
            1 => (&mut self.comp_mid_l, &mut self.comp_mid_r),
            2 => (&mut self.comp_high_l, &mut self.comp_high_r),
            _ => return,
        };

        // Preserve the band's detector features across a param update.
        let knee = comp_l.knee_db;
        let detector = comp_l.detector;
        let link = comp_l.stereo_link;

        let mut comp_new_l = BandCompressor::new(
            self.sample_rate,
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_gain_db,
            knee,
            detector,
            link,
        );
        let mut comp_new_r = BandCompressor::new(
            self.sample_rate,
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_gain_db,
            knee,
            detector,
            link,
        );

        comp_new_l.envelope_l = comp_l.envelope_l;
        comp_new_l.envelope_r = comp_l.envelope_r;
        comp_new_l.rms_mean_sq_l = comp_l.rms_mean_sq_l;
        comp_new_l.rms_mean_sq_r = comp_l.rms_mean_sq_r;
        comp_new_l.envelope_extra = comp_l.envelope_extra;
        comp_new_l.rms_mean_sq_extra = comp_l.rms_mean_sq_extra;
        comp_new_r.envelope_l = comp_r.envelope_l;
        comp_new_r.envelope_r = comp_r.envelope_r;
        comp_new_r.rms_mean_sq_l = comp_r.rms_mean_sq_l;
        comp_new_r.rms_mean_sq_r = comp_r.rms_mean_sq_r;
        comp_new_r.envelope_extra = comp_r.envelope_extra;
        comp_new_r.rms_mean_sq_extra = comp_r.rms_mean_sq_extra;

        *comp_l = comp_new_l;
        *comp_r = comp_new_r;

        // Mirror for `band_settings`. Only the fields this setter owns are
        // touched; knee / detector / link stay as `set_band_features` left
        // them, matching the "preserve detector features" intent above.
        if let Some(mirror) = self.band_user_params.get_mut(band) {
            mirror.threshold_db = threshold_db;
            mirror.ratio = ratio;
            mirror.attack_ms = attack_ms;
            mirror.release_ms = release_ms;
            mirror.makeup_gain_db = makeup_gain_db;
        }
    }

    /// Set detector features for a band: soft-knee width, detector mode and
    /// stereo linking.
    ///
    /// `gain_for_envelope` reads the precomputed `knee_half`/`recip_two_knee`
    /// constants, not `knee_db`, so the knee change must refresh them here —
    /// otherwise a knee-width edit is silently ignored by the DSP, and a
    /// `set_sample_rate` rebuild (which re-derives them from the default knee)
    /// leaves the runtime knee at the default while `knee_db` claims the
    /// configured value.
    pub fn set_band_features(
        &mut self,
        band: usize,
        knee_db: f32,
        detector: CompressorDetector,
        stereo_link: bool,
    ) {
        let (comp_l, comp_r) = match band {
            0 => (&mut self.comp_low_l, &mut self.comp_low_r),
            1 => (&mut self.comp_mid_l, &mut self.comp_mid_r),
            2 => (&mut self.comp_high_l, &mut self.comp_high_r),
            _ => return,
        };
        let knee_val = knee_db.max(0.0) as f64;
        for comp in [comp_l, comp_r] {
            comp.knee_db = knee_db.max(0.0);
            comp.knee_half = knee_val * 0.5;
            comp.recip_two_knee = if knee_val > 0.0 {
                1.0 / (2.0 * knee_val)
            } else {
                0.0
            };
            comp.detector = detector;
            comp.stereo_link = stereo_link;
        }

        if let Some(mirror) = self.band_user_params.get_mut(band) {
            mirror.knee_db = knee_db.max(0.0);
            mirror.detector = detector;
            mirror.stereo_link = stereo_link;
        }
    }

    /// Whether the multiband compressor is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Read one band's live *user-facing* parameters back.
    ///
    /// `band` is `0 = Low`, `1 = Mid`, `2 = High`; anything else yields
    /// `None`.
    ///
    /// These come from a mirror of the values the host supplied, not from the
    /// per-channel `BandCompressor`s. That distinction matters: the band
    /// compressors store *coefficients* (`attack_coeff`, `makeup_gain` as a
    /// linear factor, `threshold_db_cached` after clamping), which are what
    /// the audio path needs but are not what a UI should display. Inverting
    /// the coefficient mapping to recover milliseconds would also lose the
    /// distinction between a value the host set and the same value clamped by
    /// a range check, so the mirror is kept authoritative instead.
    pub fn band_settings(&self, band: usize) -> Option<BandSettings> {
        self.band_user_params.get(band).copied()
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.enabled {
            return (left, right);
        }

        let (ol, or_) = self.process_f64(left as f64, right as f64);
        (ol as f32, or_ as f32)
    }

    /// Process a stereo sample pair in native f64 precision.
    #[inline]
    pub fn process_f64(&mut self, left: f64, right: f64) -> (f64, f64) {
        if !self.enabled {
            return (left, right);
        }

        // Split Left
        let (l_low_raw, l_mid_high) = self.xover_low_mid_l.process_f64(left);
        // Phase align Low band with Mid/High split (compensating for the mid/high LR4 allpass shift)
        let l_low = self
            .allpass_mid_high_l
            .process(l_low_raw, &self.allpass_mid_high_coeffs);
        let (l_mid, l_high) = self.xover_mid_high_l.process_f64(l_mid_high);

        // Split Right
        let (r_low_raw, r_mid_high) = self.xover_low_mid_r.process_f64(right);
        // Phase align Low band with Mid/High split
        let r_low = self
            .allpass_mid_high_r
            .process(r_low_raw, &self.allpass_mid_high_coeffs);
        let (r_mid, r_high) = self.xover_mid_high_r.process_f64(r_mid_high);

        // Compress (stereo-linked per band by default)
        let (l_low_c, r_low_c) = self.comp_low_l.process_f64(l_low, r_low);
        let (l_mid_c, r_mid_c) = self.comp_mid_l.process_f64(l_mid, r_mid);
        let (l_high_c, r_high_c) = self.comp_high_l.process_f64(l_high, r_high);

        // Sum back
        (l_low_c + l_mid_c + l_high_c, r_low_c + r_mid_c + r_high_c)
    }

    /// Process a block of stereo frames in place. Hoists the enabled check
    /// out of the per-frame loop.
    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let (ol, or_) = self.process_f64(left[i] as f64, right[i] as f64);
            left[i] = ol as f32;
            right[i] = or_ as f32;
        }
    }

    /// Process a block of stereo frames in native f64 precision. Hoists the
    /// enabled check out of the per-frame loop.
    #[inline]
    pub fn process_block_f64(&mut self, left: &mut [f64], right: &mut [f64]) {
        if !self.enabled {
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let (ol, or_) = self.process_f64(left[i], right[i]);
            left[i] = ol;
            right[i] = or_;
        }
    }

    /// The low/mid crossover serving channel `ch`.
    fn xover_low_mid_mut(&mut self, ch: usize) -> &mut CrossoverFilter {
        match ch {
            0 => &mut self.xover_low_mid_l,
            1 => &mut self.xover_low_mid_r,
            _ => {
                let idx = ch - 2;
                if idx < self.xover_low_mid_extra.len() {
                    &mut self.xover_low_mid_extra[idx]
                } else {
                    &mut self.xover_low_mid_l
                }
            }
        }
    }

    /// The mid/high crossover serving channel `ch`.
    fn xover_mid_high_mut(&mut self, ch: usize) -> &mut CrossoverFilter {
        match ch {
            0 => &mut self.xover_mid_high_l,
            1 => &mut self.xover_mid_high_r,
            _ => {
                let idx = ch - 2;
                if idx < self.xover_mid_high_extra.len() {
                    &mut self.xover_mid_high_extra[idx]
                } else {
                    &mut self.xover_mid_high_l
                }
            }
        }
    }

    /// The low-band phase-alignment allpass state for channel `ch`.
    fn allpass_mut(&mut self, ch: usize) -> &mut BiquadState<f64> {
        match ch {
            0 => &mut self.allpass_mid_high_l,
            1 => &mut self.allpass_mid_high_r,
            _ => {
                let idx = ch - 2;
                if idx < self.allpass_mid_high_extra.len() {
                    &mut self.allpass_mid_high_extra[idx]
                } else {
                    &mut self.allpass_mid_high_l
                }
            }
        }
    }

    /// Process one multichannel frame in place (f64): split every channel
    /// into its three bands through its own crossovers, compress per band
    /// across the whole frame, and re-sum. The >2-channel twin of
    /// [`Self::process_f64`]; the stereo method above is untouched.
    fn process_frame_planes_f64(&mut self, frame: &mut [f64]) {
        let channels = frame.len().min(crate::buffer::MAX_CHANNELS);
        let coeffs = self.allpass_mid_high_coeffs;
        let mut low = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut mid = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut high = [0.0f64; crate::buffer::MAX_CHANNELS];
        for ch in 0..channels {
            let x = frame[ch];
            let (low_raw, mid_high) = self.xover_low_mid_mut(ch).process_f64(x);
            let lowv = self.allpass_mut(ch).process(low_raw, &coeffs);
            let (midv, highv) = self.xover_mid_high_mut(ch).process_f64(mid_high);
            low[ch] = lowv;
            mid[ch] = midv;
            high[ch] = highv;
        }
        self.comp_low_l.process_frame_planes(&mut low[..channels]);
        self.comp_mid_l.process_frame_planes(&mut mid[..channels]);
        self.comp_high_l.process_frame_planes(&mut high[..channels]);
        for ch in 0..channels {
            frame[ch] = low[ch] + mid[ch] + high[ch];
        }
    }

    /// Process a planar block of any channel count in place (f32).
    /// Two channels delegates to [`Self::process_block`] untouched.
    #[inline]
    pub fn process_planes_block(&mut self, planes: &mut [&mut [f32]]) {
        if !self.enabled {
            return;
        }
        let channels = planes.len();
        if channels == 2 {
            let (front, rest) = planes.split_at_mut(1);
            self.process_block(front[0], rest[0]);
            return;
        }
        if channels == 0 {
            return;
        }
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        let mut frame = [0.0f64; crate::buffer::MAX_CHANNELS];
        for i in 0..n {
            for (ch, plane) in planes.iter().enumerate() {
                frame[ch] = f64::from(plane[i]);
            }
            self.process_frame_planes_f64(&mut frame[..channels]);
            for (ch, plane) in planes.iter_mut().enumerate() {
                plane[i] = frame[ch] as f32;
            }
        }
    }

    /// Planar-block twin of [`Self::process_planes_block`] in native f64.
    /// Two channels delegates to [`Self::process_block_f64`] untouched.
    #[inline]
    pub fn process_planes_block_f64(&mut self, planes: &mut [&mut [f64]]) {
        if !self.enabled {
            return;
        }
        let channels = planes.len();
        if channels == 2 {
            let (front, rest) = planes.split_at_mut(1);
            self.process_block_f64(front[0], rest[0]);
            return;
        }
        if channels == 0 {
            return;
        }
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        let mut frame = [0.0f64; crate::buffer::MAX_CHANNELS];
        for i in 0..n {
            for (ch, plane) in planes.iter().enumerate() {
                frame[ch] = plane[i];
            }
            self.process_frame_planes_f64(&mut frame[..channels]);
            for (ch, plane) in planes.iter_mut().enumerate() {
                plane[i] = frame[ch];
            }
        }
    }

    pub fn reset(&mut self) {
        self.xover_low_mid_l.reset();
        self.xover_low_mid_r.reset();
        self.xover_mid_high_l.reset();
        self.xover_mid_high_r.reset();
        self.allpass_mid_high_l.reset();
        self.allpass_mid_high_r.reset();
        for filter in &mut self.xover_low_mid_extra {
            filter.reset();
        }
        for filter in &mut self.xover_mid_high_extra {
            filter.reset();
        }
        for state in &mut self.allpass_mid_high_extra {
            state.reset();
        }

        self.comp_low_l.reset();
        self.comp_low_r.reset();
        self.comp_mid_l.reset();
        self.comp_mid_r.reset();
        self.comp_high_l.reset();
        self.comp_high_r.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_is_passthrough() {
        let mut mb = MultibandCompressor::new(48_000.0);
        let (l, r) = mb.process(0.5, 0.5);
        assert_eq!((l, r), (0.5, 0.5));
    }

    #[test]
    fn neutral_defaults_are_transparent() {
        // The DSP defaults must be transparent: ratio 1:1 → no gain reduction
        // regardless of input level, so enabling the compressor changes nothing.
        let mut mb = MultibandCompressor::new(48_000.0);
        mb.set_enabled(true);
        let mut l = vec![1.0f32; 4800];
        let mut r = vec![1.0f32; 4800];
        mb.process_block(&mut l, &mut r);
        // Skip the crossover startup transient (first ~25%); the steady-state
        // reconstruction of DC must be unity (LP+HP sum = 1 at DC).
        for i in 3600..4800 {
            assert!(
                (l[i] - 1.0).abs() < 1e-3 && (r[i] - 1.0).abs() < 1e-3,
                "neutral default must pass 0 dBFS through unchanged at {i}: l={} r={}",
                l[i],
                r[i]
            );
        }
    }

    #[test]
    fn stereo_link_keeps_image_for_centered_bass() {
        // With stereo linking, a loud signal only on L must reduce R by the
        // same amount — no channel imbalance is introduced by the detector.
        let mut linked = MultibandCompressor::new(48_000.0);
        linked.set_enabled(true);
        linked.set_band_params(0, -20.0, 4.0, 5.0, 100.0, 0.0);

        // Loud signal on L, quiet on R (both inside the low band).
        for _ in 0..2000 {
            let _ = linked.process(0.5, 0.01);
        }
        // Keep driving L loud so the linked envelope stays above threshold.
        let mut max_l = 0.0f32;
        let mut max_r = 0.0f32;
        for _ in 0..2000 {
            let (ol, or_) = linked.process(0.5, 0.01);
            max_l = max_l.max(ol.abs());
            max_r = max_r.max(or_.abs());
        }
        assert!(max_l < 0.4, "linked low band should reduce L: {max_l}");
        // R shares L's envelope via the link, so its gain is reduced as well
        // (well below its 0.01 input) — the detector never introduces an
        // L/R imbalance of its own.
        assert!(
            max_r < 0.01 * 0.8,
            "linked R should share L's gain reduction, got {max_r}"
        );
        assert!(max_r > 0.0, "linked R must not be zeroed");
    }

    #[test]
    fn hard_knee_vs_soft_knee_continuity() {
        // Soft knee must compress gently below threshold and reach the same
        // full-ratio behaviour well above it; hard knee (knee=0) must be
        // exact ratio above threshold.
        let mut hard = BandCompressor::new(
            48_000.0,
            -12.0,
            4.0,
            1.0,
            100.0,
            0.0,
            0.0,
            CompressorDetector::Peak,
            true,
        );
        let mut soft = BandCompressor::new(
            48_000.0,
            -12.0,
            4.0,
            1.0,
            100.0,
            0.0,
            6.0,
            CompressorDetector::Peak,
            true,
        );

        // Feed a constant loud level (well above threshold) to steady state.
        for _ in 0..20000 {
            let _ = hard.process_f64(0.5, 0.5);
            let _ = soft.process_f64(0.5, 0.5);
        }
        let (hl, _) = hard.process_f64(0.5, 0.5);
        let (sl, _) = soft.process_f64(0.5, 0.5);

        // -6 dBFS input, -12 dB threshold, 4:1: reduction = 6·(1-1/4) = 4.5 dB
        // → output ≈ -10.5 dBFS ≈ 0.2985.
        let expected = 10.0_f64.powf((-6.0 - 4.5) / 20.0);
        assert!(
            (hl - expected).abs() < 1e-3,
            "hard knee full-ratio: {hl} vs {expected}"
        );
        // Soft knee asymptotes to the same law far above the knee.
        assert!(
            (sl - expected).abs() < 0.02,
            "soft knee full-ratio: {sl} vs {expected}"
        );

        // Just below the threshold, the soft knee must already be applying a
        // little reduction while the hard knee applies none.
        for _ in 0..20000 {
            let _ = hard.process_f64(0.24, 0.24);
            let _ = soft.process_f64(0.24, 0.24);
        }
        let (hl2, _) = hard.process_f64(0.24, 0.24);
        let (sl2, _) = soft.process_f64(0.24, 0.24);
        // 0.24 ≈ -12.4 dBFS — just below the -12 dB threshold.
        assert!(
            (hl2 - 0.24).abs() < 1e-3,
            "hard knee below threshold: {hl2}"
        );
        assert!(
            sl2 < 0.24,
            "soft knee should start reducing below threshold: {sl2}"
        );
    }

    #[test]
    fn rms_detector_reacts_to_level_not_transients() {
        // Instant attack so the peak detector catches the transient sample;
        // the RMS detector (10 ms window) must not.
        let mut peak = BandCompressor::new(
            48_000.0,
            -20.0,
            4.0,
            0.0001,
            100.0,
            0.0,
            0.0,
            CompressorDetector::Peak,
            true,
        );
        let mut rms = BandCompressor::new(
            48_000.0,
            -20.0,
            4.0,
            0.0001,
            100.0,
            0.0,
            0.0,
            CompressorDetector::Rms,
            true,
        );

        // Warm both to silence.
        for _ in 0..1000 {
            let _ = peak.process_f64(0.0, 0.0);
            let _ = rms.process_f64(0.0, 0.0);
        }

        // A single loud sample (~-0.9 dBFS). The peak detector computes its
        // gain from the instantaneous level and attenuates the sample itself;
        // the RMS detector's window still reads ~silence and passes it.
        let (pl, _) = peak.process_f64(0.9, 0.9);
        let (rl, _) = rms.process_f64(0.9, 0.9);
        assert!(
            pl < 0.9 * 0.5,
            "peak detector must reduce on a transient: {pl}"
        );
        assert!(
            rl > 0.9 * 0.9,
            "RMS detector should barely react to a single transient: {rl}"
        );
    }

    #[test]
    fn multichannel_planes_compress_every_channel() {
        // The linked low band must reduce every plane, centre included —
        // not just the front pair it historically processed.
        let mut mb = MultibandCompressor::new(48_000.0);
        mb.set_enabled(true);
        mb.set_band_params(0, -20.0, 4.0, 5.0, 100.0, 0.0);

        let n = 8192;
        let mut p0 = vec![0.5f32; n];
        let mut p1 = vec![0.5f32; n];
        let mut p2 = vec![0.5f32; n];
        let mut p3 = vec![0.5f32; n];
        let mut refs: [&mut [f32]; 4] = [&mut p0, &mut p1, &mut p2, &mut p3];
        mb.process_planes_block(&mut refs);
        for (ch, plane) in [&p0, &p1, &p2, &p3].iter().enumerate() {
            let settled = plane[n - 256..]
                .iter()
                .map(|s| s.abs())
                .fold(0.0f32, f32::max);
            assert!(
                settled < 0.45 && settled > 0.0,
                "channel {ch} must be compressed by the linked low band: {settled}"
            );
        }
    }

    #[test]
    fn test_multiband_crossover_phase_aligned_spectrum() {
        let sr = 48_000.0;
        let mut mb = MultibandCompressor::new(sr);
        mb.set_enabled(true);

        // Test frequencies including the crossover frequencies (250 Hz, 4000 Hz)
        let freqs = [60.0, 150.0, 250.0, 500.0, 1000.0, 2500.0, 4000.0, 8000.0];
        for f in freqs {
            mb.reset();
            let w = std::f64::consts::TAU * f / sr as f64;
            let mut peak_out: f64 = 0.0;
            // Let the filter settle over 4000 samples
            for i in 0..4000 {
                let x = (w * i as f64).sin();
                let (ol, _) = mb.process_f64(x, x);
                if i > 2500 {
                    peak_out = peak_out.max(ol.abs());
                }
            }
            let diff_db = 20.0 * peak_out.log10().abs();
            assert!(
                diff_db < 0.2,
                "Frequency {f} Hz reconstruction error too large: {diff_db:.4} dB"
            );
        }
    }
}
