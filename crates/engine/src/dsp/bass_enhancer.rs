//! Psychoacoustic Missing Fundamental Bass Enhancer.
//!
//! # Overview
//!
//! Physical loudspeakers and headphones have physical limitations reproducing
//! sub-bass (< 80 Hz) without massive cone excursion, intermodulation distortion,
//! and amplifier clipping.
//!
//! Based on the "missing fundamental" psychoacoustic phenomenon (used in
//! JamesDSP and MaxxBass), this processor extracts sub-bass, eliminates
//! inaudible infrasonic rumble (< 30 Hz), generates an aligned harmonic series
//! (2nd and 3rd harmonics), and bandpasses them into the 80–140 Hz region.
//!
//! The human auditory cortex reconstructs the low pitch from its harmonic
//! structure, creating the perception of deep, thunderous, chest-thumping bass
//! with significantly reduced physical transducer excursion and zero limiter pumping.
//!
//! # Realtime Safety
//!
//! Fully zero-allocation. Operates on pre-allocated state variables and SVF
//! filter cores.

use crate::dsp::equalizer::svf::{SvfFilter, SvfMode};

/// Centre of the harmonic bandpass in Hz. The generated harmonics are placed
/// where the ear reads low-end punch, not in the 160–250 Hz low-mid that turns
/// a synthesized octave into boxiness.
const HARMONIC_CENTER_HZ: f64 = 110.0;

/// Harmonic bandpass Q. With the 110 Hz centre this puts the −3 dB corners at
/// ≈86 Hz and ≈141 Hz, i.e. the whole 80–140 Hz punch region and nothing above
/// it. Q is kept at 2 rather than raised: a narrower band would ring at the
/// harmonic rate and start to sound like a resonance instead of bass.
const HARMONIC_Q: f64 = 2.0;

/// Configuration parameters for the psychoacoustic bass enhancer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BassEnhancerParams {
    /// Crossover frequency in Hz (typically 60.0 to 120.0, default 80.0).
    pub crossover_hz: f32,
    /// Subsonic highpass cutoff in Hz to remove infrasound (default 30.0).
    pub subsonic_cut_hz: f32,
    /// Harmonic drive / saturation amount (0.5 to 4.0, default 1.5).
    pub drive: f32,
    /// Mix level of generated harmonics (0.0 to 1.0, default 0.35).
    pub harmonics_mix: f32,
    /// Direct sub-bass pass-through level (0.0 to 1.0, default 1.0).
    pub direct_sub_mix: f32,
    /// Master enable switch.
    pub enabled: bool,
}

impl Default for BassEnhancerParams {
    fn default() -> Self {
        Self {
            crossover_hz: 80.0,
            subsonic_cut_hz: 30.0,
            drive: 1.5,
            harmonics_mix: 0.35,
            direct_sub_mix: 1.0,
            enabled: false,
        }
    }
}

/// Convert the durable config into the DSP parameter block.
impl From<&config::BassEnhancerConfig> for BassEnhancerParams {
    fn from(config: &config::BassEnhancerConfig) -> Self {
        Self {
            crossover_hz: config.crossover_hz,
            subsonic_cut_hz: config.subsonic_cut_hz,
            drive: config.drive,
            harmonics_mix: config.harmonics_mix,
            direct_sub_mix: config.direct_sub_mix,
            enabled: config.enabled,
        }
    }
}

/// Stereo Psychoacoustic Bass Enhancer.
///
/// The sub/dry split is a **Linkwitz-Riley 4th-order** crossover (two
/// cascaded 2nd-order Butterworth sections per path). The LR4 alignment is
/// required by the recombination below: a single 2nd-order Butterworth
/// LP/HP pair is only *power*-complementary, so `dry + sub` re-sums with a
/// several-dB suckout at the crossover (the LR re-sum is magnitude-flat —
/// the classic LR4 allpass property).
#[derive(Debug, Clone)]
pub struct BassEnhancer {
    params: BassEnhancerParams,
    // Per-channel crossover, section A (splits the input; its LP feeds the
    // LP chain and its HP feeds the HP chain).
    crossover_l: SvfFilter<f64>,
    crossover_r: SvfFilter<f64>,
    // Per-channel crossover, section B of each path (LR4 cascade).
    crossover_lp2_l: SvfFilter<f64>,
    crossover_lp2_r: SvfFilter<f64>,
    crossover_hp2_l: SvfFilter<f64>,
    crossover_hp2_r: SvfFilter<f64>,
    // Subsonic rumble filters (highpass sub-bass at 30 Hz)
    subsonic_l: SvfFilter<f64>,
    subsonic_r: SvfFilter<f64>,
    // Bandpass filters to focus generated harmonics into 80-140 Hz
    harmonic_bpf_l: SvfFilter<f64>,
    harmonic_bpf_r: SvfFilter<f64>,
    // DC blocker states for the non-linear asymmetric shaper
    dc_x1_l: f64,
    dc_y1_l: f64,
    dc_x1_r: f64,
    dc_y1_r: f64,
    /// Sample-rate invariant DC blocker pole: R = exp(-2*pi * 10 Hz / fs).
    dc_pole: f64,
    sample_rate: f32,
}

impl Default for BassEnhancer {
    fn default() -> Self {
        Self::new(44100.0)
    }
}

impl BassEnhancer {
    /// Create a new bass enhancer initialized for the given sample rate.
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate <= 0.0 || !sample_rate.is_finite() {
            44100.0
        } else {
            sample_rate
        };
        let mut enhancer = Self {
            params: BassEnhancerParams::default(),
            crossover_l: SvfFilter::new(sr as f64),
            crossover_r: SvfFilter::new(sr as f64),
            crossover_lp2_l: SvfFilter::new(sr as f64),
            crossover_lp2_r: SvfFilter::new(sr as f64),
            crossover_hp2_l: SvfFilter::new(sr as f64),
            crossover_hp2_r: SvfFilter::new(sr as f64),
            subsonic_l: SvfFilter::new(sr as f64),
            subsonic_r: SvfFilter::new(sr as f64),
            harmonic_bpf_l: SvfFilter::new(sr as f64),
            harmonic_bpf_r: SvfFilter::new(sr as f64),
            dc_x1_l: 0.0,
            dc_y1_l: 0.0,
            dc_x1_r: 0.0,
            dc_y1_r: 0.0,
            dc_pole: (-std::f64::consts::TAU * 10.0 / (sr as f64).max(1000.0)).exp(),
            sample_rate: sr,
        };
        enhancer.recompute_filters();
        enhancer
    }

    /// Update the configuration parameters.
    pub fn set_params(&mut self, params: BassEnhancerParams) {
        self.params = params;
        self.recompute_filters();
    }

    /// Current configuration parameters.
    #[inline]
    pub fn params(&self) -> &BassEnhancerParams {
        &self.params
    }

    /// Whether the bass enhancer is active.
    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.params.enabled
    }

    /// Set enabled state.
    #[inline]
    pub fn set_enabled(&mut self, enabled: bool) {
        self.params.enabled = enabled;
    }

    /// Update the sample rate and recompute filters.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = if sample_rate <= 0.0 || !sample_rate.is_finite() {
            44100.0
        } else {
            sample_rate
        };
        self.sample_rate = sr;
        self.crossover_l = SvfFilter::new(sr as f64);
        self.crossover_r = SvfFilter::new(sr as f64);
        self.crossover_lp2_l = SvfFilter::new(sr as f64);
        self.crossover_lp2_r = SvfFilter::new(sr as f64);
        self.crossover_hp2_l = SvfFilter::new(sr as f64);
        self.crossover_hp2_r = SvfFilter::new(sr as f64);
        self.subsonic_l = SvfFilter::new(sr as f64);
        self.subsonic_r = SvfFilter::new(sr as f64);
        self.harmonic_bpf_l = SvfFilter::new(sr as f64);
        self.harmonic_bpf_r = SvfFilter::new(sr as f64);
        self.recompute_filters();
    }

    fn recompute_filters(&mut self) {
        let co_hz = self.params.crossover_hz.clamp(40.0, 200.0) as f64;
        let sub_hz = self.params.subsonic_cut_hz.clamp(15.0, 50.0) as f64;

        let q_butterworth = std::f64::consts::FRAC_1_SQRT_2;
        // LR4: both cascaded sections share the cutoff and the Butterworth Q.
        self.crossover_l.set_params(co_hz, q_butterworth);
        self.crossover_r.set_params(co_hz, q_butterworth);
        self.crossover_lp2_l.set_params(co_hz, q_butterworth);
        self.crossover_lp2_r.set_params(co_hz, q_butterworth);
        self.crossover_hp2_l.set_params(co_hz, q_butterworth);
        self.crossover_hp2_r.set_params(co_hz, q_butterworth);

        self.subsonic_l.set_params(sub_hz, q_butterworth);
        self.subsonic_r.set_params(sub_hz, q_butterworth);

        // Below 160 Hz: that is the low-mid "mud" region, and the audible
        // second harmonic of an 80 Hz fundamental used to land squarely in it.
        self.harmonic_bpf_l
            .set_params(HARMONIC_CENTER_HZ, HARMONIC_Q);
        self.harmonic_bpf_r
            .set_params(HARMONIC_CENTER_HZ, HARMONIC_Q);

        // Calculate sample-rate invariant DC blocker pole:
        // Discrete 1-pole filter: y[n] = x[n] - x[n-1] + R * y[n-1].
        // Cutoff f_c = 10 Hz gives R = exp(-2*pi * 10 / fs).
        let sr = (self.sample_rate as f64).max(1000.0);
        self.dc_pole = (-std::f64::consts::TAU * 10.0 / sr)
            .exp()
            .clamp(0.9, 0.9999);
    }

    /// Reset state memories.
    pub fn reset(&mut self) {
        self.crossover_l.reset();
        self.crossover_r.reset();
        self.crossover_lp2_l.reset();
        self.crossover_lp2_r.reset();
        self.crossover_hp2_l.reset();
        self.crossover_hp2_r.reset();
        self.subsonic_l.reset();
        self.subsonic_r.reset();
        self.harmonic_bpf_l.reset();
        self.harmonic_bpf_r.reset();
        self.dc_x1_l = 0.0;
        self.dc_y1_l = 0.0;
        self.dc_x1_r = 0.0;
        self.dc_y1_r = 0.0;
    }

    /// Process a stereo sample pair in `f64`.
    #[inline(always)]
    pub fn process_sample(&mut self, left: f64, right: f64) -> (f64, f64) {
        if !self.params.enabled {
            return (left, right);
        }

        if !left.is_finite() || !right.is_finite() {
            self.reset();
            return (0.0, 0.0);
        }

        let drive = self.params.drive.clamp(0.1, 8.0) as f64;
        let h_mix = self.params.harmonics_mix.clamp(0.0, 2.0) as f64;
        let sub_mix = self.params.direct_sub_mix.clamp(0.0, 1.0) as f64;

        // 1. LR4 crossover split, section A: its LP output seeds the sub
        // chain and its HP output seeds the dry chain (see the struct docs
        // for why the split is 4th-order).
        let (sub1_l, _, dry1_l, _) = self.crossover_l.process_multimode(left);
        let (sub1_r, _, dry1_r, _) = self.crossover_r.process_multimode(right);

        // 2. LR4 section B: each path cascades a second identical section.
        let (sub2_l, _, _, _) = self.crossover_lp2_l.process_multimode(sub1_l);
        let (sub2_r, _, _, _) = self.crossover_lp2_r.process_multimode(sub1_r);
        let (_, _, dry_l, _) = self.crossover_hp2_l.process_multimode(dry1_l);
        let (_, _, dry_r, _) = self.crossover_hp2_r.process_multimode(dry1_r);

        // 3. Highpass sub-bass to remove subsonic rumble
        let rumble_free_l = self.subsonic_l.process(sub2_l, SvfMode::HighPass);
        let rumble_free_r = self.subsonic_r.process(sub2_r, SvfMode::HighPass);

        // 4. Generate bounded 2nd (warm octave) and 3rd (punch) harmonics.
        // Strictly even `(t2 * t2)` produces genuine octave harmonics (DC removed below)
        // instead of odd-symmetric distortion, while `tanh` keeps gain bounded at max drive.
        let xl = rumble_free_l * drive;
        let xr = rumble_free_r * drive;

        let t2_l = (xl * 0.85).tanh();
        let t3_l = (xl * 0.75).tanh();
        let sat_l = 0.55 * (t2_l * t2_l) + 0.45 * (t3_l * t3_l * t3_l);

        let t2_r = (xr * 0.85).tanh();
        let t3_r = (xr * 0.75).tanh();
        let sat_r = 0.55 * (t2_r * t2_r) + 0.45 * (t3_r * t3_r * t3_r);

        // 5. Sample-rate invariant DC Blocker on generated harmonics with denormal flushing
        let dc_l =
            crate::buffer::flush_denormal_f64(sat_l - self.dc_x1_l + self.dc_pole * self.dc_y1_l);
        self.dc_x1_l = crate::buffer::flush_denormal_f64(sat_l);
        self.dc_y1_l = if dc_l.is_finite() { dc_l } else { 0.0 };

        let dc_r =
            crate::buffer::flush_denormal_f64(sat_r - self.dc_x1_r + self.dc_pole * self.dc_y1_r);
        self.dc_x1_r = crate::buffer::flush_denormal_f64(sat_r);
        self.dc_y1_r = if dc_r.is_finite() { dc_r } else { 0.0 };

        // 6. Bandpass the harmonics into the audible 80-140 Hz punch range
        let (_, harm_l, _, _) = self.harmonic_bpf_l.process_multimode(self.dc_y1_l);
        let (_, harm_r, _, _) = self.harmonic_bpf_r.process_multimode(self.dc_y1_r);

        // 7. Sum: Dry Highs + Direct Sub (scaled) + Synthesized Harmonics
        let out_l = dry_l + (rumble_free_l * sub_mix) + (harm_l * h_mix);
        let out_r = dry_r + (rumble_free_r * sub_mix) + (harm_r * h_mix);

        let final_l = if out_l.is_finite() { out_l } else { 0.0 };
        let final_r = if out_r.is_finite() { out_r } else { 0.0 };

        (final_l, final_r)
    }

    /// Process a block of stereo frames in place.
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.params.enabled {
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let (out_l, out_r) = self.process_sample(left[i] as f64, right[i] as f64);
            left[i] = out_l as f32;
            right[i] = out_r as f32;
        }
    }

    /// Process a block of native `f64` stereo frames in place.
    pub fn process_block_f64(&mut self, left: &mut [f64], right: &mut [f64]) {
        if !self.params.enabled {
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let (out_l, out_r) = self.process_sample(left[i], right[i]);
            left[i] = out_l;
            right[i] = out_r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bass_enhancer_disabled_is_exact_passthrough() {
        let mut be = BassEnhancer::new(44100.0);
        be.params.enabled = false;

        let (out_l, out_r) = be.process_sample(0.5, -0.5);
        assert_eq!(out_l, 0.5);
        assert_eq!(out_r, -0.5);
    }

    #[test]
    fn test_bass_enhancer_generates_harmonics_for_low_sine() {
        let mut be = BassEnhancer::new(48000.0);
        be.params.enabled = true;
        be.params.drive = 2.0;
        be.params.harmonics_mix = 0.5;
        be.params.direct_sub_mix = 0.0; // Mute direct sub to observe purely synthesized energy

        // Feed a 40 Hz sub-bass sine wave
        let f0 = 40.0;
        let mut max_out = 0.0f64;
        for i in 0..4800 {
            let t = i as f64 / 48000.0;
            let sample = (2.0 * std::f64::consts::PI * f0 * t).sin();
            let (out_l, _) = be.process_sample(sample, sample);
            if i > 2400 {
                max_out = max_out.max(out_l.abs());
            }
        }
        // With direct sub muted, output energy must be non-zero because of the missing fundamental harmonics
        assert!(
            max_out > 0.05,
            "harmonics must be generated from 40 Hz fundamental, got {max_out}"
        );
    }

    /// The LR4 recombination contract: with the harmonic path off and the
    /// sub band re-added at unity, `dry + sub` must re-sum to (≈) unity
    /// magnitude across the crossover. A 2nd-order Butterworth pair fails
    /// this — its re-sum dips several dB around the cutoff — which is why
    /// the split is 4th-order (see the struct docs).
    #[test]
    fn crossover_resum_is_flat_across_the_crossover() {
        let sr = 48_000.0f64;
        for &f0 in &[63.0, 80.0, 100.0, 125.0, 160.0] {
            // At and above the crossover the LR4 re-sum is the property under
            // test and must hold tightly (±0.5 dB). Below the crossover the
            // sub path additionally runs through the 30 Hz subsonic
            // high-pass, whose non-unity gain (−0.2 dB at 63 Hz) and ≈40°
            // phase at 2.1× its cutoff perturb the coherent re-sum; ±0.8 dB
            // there still leaves it an order of magnitude better than the
            // −5…−10 dB suckout of the 2nd-order split this fix removed.
            let tol_db = if f0 < 80.0 { 0.8 } else { 0.5 };
            let mut be = BassEnhancer::new(sr as f32);
            be.params.enabled = true;
            be.params.harmonics_mix = 0.0;
            be.params.direct_sub_mix = 1.0;

            let n = sr as usize; // 1 s: ample settling
            let mut in_sq = 0.0f64;
            let mut out_sq = 0.0f64;
            let measure_from = n / 2;
            for i in 0..n {
                let t = i as f64 / sr;
                let sample = 0.1 * (std::f64::consts::TAU * f0 * t).sin();
                let (out_l, _) = be.process_sample(sample, sample);
                if i >= measure_from {
                    in_sq += sample * sample;
                    out_sq += out_l * out_l;
                }
            }
            let ratio_db = 10.0 * (out_sq / in_sq.max(1e-20)).log10();
            assert!(
                ratio_db.abs() < tol_db,
                "re-sum at {f0} Hz must be flat (±{tol_db} dB), got {ratio_db:.2} dB"
            );
        }
    }

    /// The subsonic rumble cut must survive the LR4 change: at 20 Hz the
    /// sub path's 30 Hz high-pass still removes the content.
    #[test]
    fn subsonic_cut_still_removes_rumble() {
        let sr = 48_000.0f64;
        let mut be = BassEnhancer::new(sr as f32);
        be.params.enabled = true;
        be.params.harmonics_mix = 0.0;
        be.params.direct_sub_mix = 1.0;

        let n = sr as usize;
        let mut in_sq = 0.0f64;
        let mut out_sq = 0.0f64;
        for i in 0..n {
            let t = i as f64 / sr;
            let sample = 0.1 * (std::f64::consts::TAU * 20.0 * t).sin();
            let (out_l, _) = be.process_sample(sample, sample);
            if i >= n / 2 {
                in_sq += sample * sample;
                out_sq += out_l * out_l;
            }
        }
        let ratio_db = 10.0 * (out_sq / in_sq.max(1e-20)).log10();
        assert!(
            ratio_db < -6.0,
            "20 Hz must be attenuated by the subsonic cut, got {ratio_db:.2} dB"
        );
    }

    /// The generated harmonics must reinforce the 80–140 Hz punch region, not
    /// the 160 Hz low-mid the band was centred on before. Measured on the
    /// filter itself so the assertion is about placement, not about how much
    /// of a particular tone survives the sub-band crossover.
    #[test]
    fn harmonic_bandpass_targets_the_punch_region() {
        let sr = 48_000.0f64;

        fn band_gain_db(sr: f64, freq_hz: f64) -> f64 {
            let mut be = BassEnhancer::new(sr as f32);
            let n = sr as usize / 2;
            let start = n / 2;
            let mut sum_sq = 0.0f64;
            for i in 0..n {
                let t = i as f64 / sr;
                let x = (std::f64::consts::TAU * freq_hz * t).sin();
                let (_, band, _, _) = be.harmonic_bpf_l.process_multimode(x);
                if i >= start {
                    sum_sq += band * band;
                }
            }
            let rms = (sum_sq / (n - start) as f64).sqrt();
            // Input sine RMS is 1/sqrt(2); report the filter gain in dB.
            20.0 * (rms * std::f64::consts::SQRT_2).log10()
        }

        let in_band = band_gain_db(sr, 110.0);
        let at_160 = band_gain_db(sr, 160.0);
        assert!(
            in_band > -3.0,
            "110 Hz must sit in the pass band, got {in_band:.2} dB"
        );
        assert!(
            at_160 < in_band - 3.0,
            "160 Hz must be outside the punch region, got {at_160:.2} dB vs {in_band:.2} dB"
        );
    }

    #[test]
    fn test_bass_enhancer_finite_and_bounded() {
        let mut be = BassEnhancer::new(44100.0);
        be.params.enabled = true;
        be.params.drive = 4.0;

        for i in 0..1000 {
            let s = if i % 2 == 0 { 1.0 } else { -1.0 };
            let (l, r) = be.process_sample(s, s);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() < 10.0 && r.abs() < 10.0);
        }
    }

    #[test]
    fn test_bass_enhancer_dc_pole_sample_rate_invariance() {
        // At 48 kHz, 96 kHz, and 192 kHz, the DC blocker cutoff frequency must remain around 10 Hz
        let be48 = BassEnhancer::new(48000.0);
        let be96 = BassEnhancer::new(96000.0);
        let be192 = BassEnhancer::new(192000.0);

        // Calculate approximate cutoff in Hz: f_c = (1 - R) * f_s / (2 * pi)
        let fc48 = (1.0 - be48.dc_pole) * 48000.0 / std::f64::consts::TAU;
        let fc96 = (1.0 - be96.dc_pole) * 96000.0 / std::f64::consts::TAU;
        let fc192 = (1.0 - be192.dc_pole) * 192000.0 / std::f64::consts::TAU;

        assert!(
            (fc48 - 10.0).abs() < 0.5,
            "48k DC cutoff should be ~10 Hz, got {fc48}"
        );
        assert!(
            (fc96 - 10.0).abs() < 0.5,
            "96k DC cutoff should be ~10 Hz, got {fc96}"
        );
        assert!(
            (fc192 - 10.0).abs() < 0.5,
            "192k DC cutoff should be ~10 Hz, got {fc192}"
        );
    }

    #[test]
    fn test_bass_enhancer_non_finite_rejection() {
        let mut be = BassEnhancer::new(48000.0);
        be.params.enabled = true;

        let (out_l, out_r) = be.process_sample(f64::NAN, 0.5);
        assert_eq!(out_l, 0.0);
        assert_eq!(out_r, 0.0);

        // Immediately following normal audio should be clean and finite
        let (clean_l, clean_r) = be.process_sample(0.5, 0.5);
        assert!(clean_l.is_finite() && clean_r.is_finite());
    }

    #[test]
    fn test_bass_enhancer_generates_second_harmonic() {
        let sr = 48_000.0f64;
        let mut be = BassEnhancer::new(sr as f32);
        be.set_params(BassEnhancerParams {
            enabled: true,
            crossover_hz: 100.0,
            subsonic_cut_hz: 25.0,
            drive: 2.0,
            harmonics_mix: 1.0,
            direct_sub_mix: 0.0,
        });

        let f0 = 60.0f64;
        let f2 = 120.0f64;
        let n = 48_000usize;
        let start = 24_000usize;
        let mut re2 = 0.0f64;
        let mut im2 = 0.0f64;
        for i in 0..n {
            let t = i as f64 / sr;
            let s = 0.4 * (std::f64::consts::TAU * f0 * t).sin();
            let (out_l, _) = be.process_sample(s, s);
            if i >= start {
                let phase = std::f64::consts::TAU * f2 * t;
                re2 += out_l * phase.cos();
                im2 += out_l * phase.sin();
            }
        }
        let mag2 = (re2 * re2 + im2 * im2).sqrt() * 2.0 / (n - start) as f64;
        assert!(
            mag2 > 0.02,
            "60 Hz sub should generate significant 120 Hz 2nd harmonic warmth, got mag2={mag2:.5}"
        );
    }

    #[test]
    fn test_bass_enhancer_max_drive_bounded() {
        let sr = 48_000.0f64;
        let mut be = BassEnhancer::new(sr as f32);
        be.set_params(BassEnhancerParams {
            enabled: true,
            crossover_hz: 100.0,
            subsonic_cut_hz: 25.0,
            drive: 8.0,
            harmonics_mix: 2.0,
            direct_sub_mix: 1.0,
        });

        let mut peak = 0.0f64;
        for i in 0..24_000 {
            let t = i as f64 / sr;
            let s = 0.8 * (std::f64::consts::TAU * 55.0 * t).sin();
            let (out_l, out_r) = be.process_sample(s, s);
            peak = peak.max(out_l.abs()).max(out_r.abs());
        }
        assert!(
            peak < 3.5,
            "extreme drive=8.0 must stay smoothly bounded instead of runaway gain, peak={peak:.2}"
        );
    }
}
