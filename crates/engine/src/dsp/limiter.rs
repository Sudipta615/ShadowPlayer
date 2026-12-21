//! Lookahead brick-wall limiter — Poweramp-class architecture
//!
//! ## Architecture
//!
//! ```text
//! input
//!   │
//!   ├─► peak envelope scanner (lookahead window)
//!   │         │
//!   │         ▼
//!   │   desired gain (from future max peak)
//!   │         │
//!   │         ▼
//!   │   attack/release smoothing
//!   │         │
//!   ├─► delay line (lookahead_samples)
//!   │         │
//!   └─► delayed audio × gain ──► output
//! ```
//!
//! The key improvement over the previous version is that `desired_gain` is
//! computed from the **maximum peak within the lookahead window**, not from the
//! current sample alone.  This means the gain reduction begins before the
//! loudest transient arrives at the output, not after.
//!
//! ## True-Peak Mode
//!
//! When `TruePeakMode::Fir4x` is active, the peak detector oversamples the
//! signal 4× using a polyphase FIR low-pass filter before computing the
//! envelope maximum.  This catches inter-sample peaks that a DAC's
//! reconstruction filter would produce even when no individual PCM sample
//! exceeds the ceiling.
//!
//! ## Limiter vs Saturation
//!
//! [`LimiterMode::Transparent`] is a clean dynamics protector — gain reduction
//! only, no non-linearity added.
//!
//! [`LimiterMode::Saturate`] applies a smooth exponential soft-clip *after*
//! gain reduction.  This is intentional coloration, not limiter behavior.
//! The UI should present these as separate features: **Limiter** and
//! **Clipper/Saturation**.

use crate::buffer::AudioFrame;
use crate::dsp::equalizer::svf::SvfFilter;
use crate::dsp::true_peak::TruePeakMeter;

// The 4× polyphase FIR true-peak detector lives in `crate::dsp::true_peak`
// and is shared with the loudness meter and the offline scanner, so "true
// peak" means the same thing across the whole engine. It is a
// Kaiser-windowed sinc design with <0.01 dB passband ripple and ≥100 dB
// stopband attenuation (see `crate::dsp::true_peak` for the design spec).

// ─────────────────────────────────────────────────────────────────────────────
// Public enums
// ─────────────────────────────────────────────────────────────────────────────

/// Peak detection mode for the limiter's gain-reduction detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TruePeakMode {
    /// Fast path: peak = max(|L|, |R|) per sample.
    /// No oversampling.  Equivalent to the old `true_peak_enabled = false`.
    ///
    /// **Not the default, and opt-in only for a reason:** this mode limits
    /// *samples*, not the reconstructed waveform. An fs/4 45° sine at 0 dBFS
    /// has sample peaks of 0.707 but reconstructs to +3 dBTP, so a limiter
    /// using this detector can sit at unity gain and still emit a signal three
    /// decibels over the ceiling it claims to be enforcing. Arming the
    /// detector is the only way a ceiling is a ceiling.
    SamplePeak,

    /// Proper ITU-R BS.1770-class true-peak: 4× FIR oversampling.
    /// Detects inter-sample peaks the DAC reconstruction filter would produce.
    /// Replaces the old, incorrect "4× linear interpolation" mode.
    ///
    /// The default, because the alternative silently under-protects. It costs
    /// 400 MACs per sample per channel and adds
    /// `true_peak::detector_delay_samples()` = 50 samples of latency, which
    /// the limiter's own delay line already accounts for
    /// (`LookaheadLimiter::audio_delay_samples`, published as
    /// [`LookaheadLimiter::latency_ms`]) and which the latency policy reserves
    /// separately (`engine_plan::limiter_group_delay_ms`).
    #[default]
    Fir4x,
}

/// Post-gain mode: controls what happens after the gain-reduction multiplier.
///
/// Defined in the `config` crate so the persisted [`config::LimiterConfig`] owns
/// it — a mode chosen on the live graph used to be lost on the next generation
/// rebuild. Re-exported here because that is where the limiter's callers expect
/// it; there is still exactly one definition.
pub use config::LimiterMode;

// ─────────────────────────────────────────────────────────────────────────────
// LookaheadLimiter
// ─────────────────────────────────────────────────────────────────────────────

/// Lookahead brick-wall limiter with predictive gain envelope.
///
/// The limiter scans a rolling window of future peak values (within the
/// lookahead delay) to compute the required gain *before* the loudest
/// transient arrives at the output.  This eliminates the overshoot that
/// the previous implementation (attack smoothing from current peak) could
/// produce when attack time ≥ lookahead time.
pub struct LookaheadLimiter {
    // ── Configuration ──────────────────────────────────────────────────────
    ceiling_linear: f32,
    attack_secs: f32,
    release_secs: f32,
    lookahead_secs: f32,
    lookahead_samples: usize,
    sample_rate: f32,
    mode: LimiterMode,
    true_peak_mode: TruePeakMode,
    enabled: bool,

    // ── Delay lines (multichannel, native f64) ──────────────────────────
    delay_lines: [Vec<f64>; crate::buffer::MAX_CHANNELS],
    delay_write_pos: usize,

    // ── Monotonic deque for O(1) sliding-window maximum ───────────────────
    /// Maintains (sample_index, peak_value) pairs in strictly decreasing order.
    /// The front element is always the maximum peak within the lookahead window.
    monotonic_deque: std::collections::VecDeque<(usize, f32)>,
    sample_counter: usize,

    /// Per-channel sliding-window detectors, used only while
    /// `stereo_link < 1.0`.
    ///
    /// A linked limiter takes the maximum over every channel and applies one
    /// gain to all of them, which is what preserves spatial imaging — and is
    /// why that is the default. Unlinked, each channel needs its own window,
    /// because a window shared between channels *is* the link. Maintained
    /// lazily, so the linked path still costs one float compare per sample.
    link_deques: [std::collections::VecDeque<(usize, f32)>; crate::buffer::MAX_CHANNELS],

    // ── Gain smoothing ─────────────────────────────────────────────────────
    current_gain: f32,
    /// Per-channel gain state for the *unlinked* detector, one smoothed gain
    /// per channel.
    ///
    /// This MUST be struct state, not a per-sample local. It used to be
    /// declared as `let mut per_channel_gain = [1.0; MAX_CHANNELS];` inside
    /// `process_sample_multichannel`, which re-seeded it to unity on every
    /// sample and made the one-pole smoothing memoryless:
    ///
    /// ```text
    /// g = desired + (1.0 - desired) * coeff
    /// ```
    ///
    /// At the documented defaults (48 kHz, 0.5 ms attack, 100 ms release)
    /// `attack_coeff = exp(-1/24) = 0.9592`, so the gain converged to
    /// `1 − 0.0408·(1 − desired)` — about **4 % of the required reduction**
    /// during attack and **0.02 %** during release. With `stereo_link < 1.0`
    /// the unlinked path therefore barely limited at all and the result fell
    /// through to the hard clip at the ceiling: the "limiter" was a clipper.
    /// Moving `link` from 1.0 also stepped the applied gain discontinuously,
    /// which is the one thing the module doc says a limiter must never do.
    channel_gains: [f32; crate::buffer::MAX_CHANNELS],
    attack_coeff: f32,
    release_coeff: f32,
    stereo_link: f32,
    fast_release_coeff: f32,
    slow_release_coeff: f32,
    rms_history: f32,
    rms_coeff: f32,

    // ── FIR state (for TruePeakMode::Fir4x) ──────────────────────────────
    // Shared `TruePeakMeter` implementation (one per channel) — the same
    // detector the loudness meter and the offline scanner use.
    fir_meters: [TruePeakMeter; crate::buffer::MAX_CHANNELS],

    /// Previous input samples per channel for 1st-order ADAA soft-clip anti-aliasing.
    saturate_prev_x: [f64; crate::buffer::MAX_CHANNELS],

    // ── Split-band dynamic bass protection (LimiterMode::BassSafe) ────────
    /// Section A of the LR4 split (its LP seeds the low chain, its HP the
    /// high chain).
    bass_xover1: [SvfFilter<f64>; crate::buffer::MAX_CHANNELS],
    bass_xover_lp2: [SvfFilter<f64>; crate::buffer::MAX_CHANNELS],
    bass_xover_hp2: [SvfFilter<f64>; crate::buffer::MAX_CHANNELS],
    /// The gain the low band is currently being scaled by.
    bass_low_gain: f64,
    /// Peak envelope of the low band, in linear amplitude.
    ///
    /// The bass limiter's gain is a function of **this envelope**, never of
    /// the sample. A gain computed per sample and applied to a 40 Hz waveform
    /// modulates within the cycle and therefore *is* a distortion generator;
    /// a gain that follows a 4 ms envelope with a 20 ms peak-hold is flat
    /// across every cycle down to 25 Hz and contributes no harmonics at all.
    bass_low_env: f64,
    /// Remaining peak-hold samples for `bass_low_env` (20 ms) before release
    /// begins, eliminating steady-state bass ripple while allowing fast 90 ms
    /// kick-transient recovery.
    bass_low_hold_left: usize,
    bass_low_hold_samples: usize,
    /// Peak envelope of the high band, same follower. Used to size the bass
    /// budget: the two bands have to sum under the ceiling, so the part of
    /// the ceiling the mids are using is not available to the bass.
    bass_high_env: f64,
    bass_env_att_coeff: f64,
    bass_env_rel_coeff: f64,
    /// Slew coefficient for the applied bass gain's attack (12 ms).
    ///
    /// The envelope follower is fast (4 ms) so the *target* gain tracks
    /// transients, but slewing the applied gain toward it at the same rate
    /// left a few percent of amplitude modulation at twice the bass
    /// frequency — audible as harmonics on sustained low tones. The slower
    /// slew holds the gain steadier across a bass cycle; the broadband
    /// lookahead stage catches the first cycle of a sudden transient.
    bass_gain_att_coeff: f64,
    /// Active positive Bass Shelf priority boost (dB) reported by the EQ
    /// stage, used only in `BassSafe` mode to grant boosted bass extra ceiling
    /// room on hot masters without pumping.
    bass_priority_db: f64,
    /// Minimum linear high-band yield gain for heavy bass boosts.
    bass_min_high_yield_linear: f64,
    /// Minimum linear high-band yield gain when dense upper-band energy
    /// (> 42 % of ceiling) competes with boosted bass.
    bass_dense_min_high_yield_linear: f64,
    /// Slowly slewed high-band yield multiplier (350 ms attack / 800 ms release)
    /// so vocal levels never pump on kick hits.
    bass_high_yield_gain: f64,
    bass_high_yield_att_coeff: f64,
    bass_high_yield_rel_coeff: f64,

    // ── Running peak metrics ──────────────────────────────────────────────
    /// Maximum true-peak observed since last `reset_peak_meters()`.
    max_true_peak: f32,
    /// Maximum sample peak observed since last `reset_peak_meters()`.
    max_sample_peak: f32,

    // ── Audio-path diagnostics (latched, never logged here) ───────────────
    /// NaN input samples substituted with silence since construction.
    ///
    /// The substitution is the right behaviour; the `log::error!` that used
    /// to accompany it ran once per sample per channel on the audio thread.
    nan_substitutions: u32,
    /// Times the sliding-window peak deque hit its capacity invariant and
    /// had to be reset. Non-zero is a limiter-construction bug, not a
    /// runtime condition.
    deque_resets: u32,
}

impl LookaheadLimiter {
    /// Return the measured DC gains of the 4 polyphase branches.
    /// For a correctly normalized filter, each branch DC gain equals ~1.000000.
    pub fn fir_branch_dc_gains() -> [f64; 4] {
        crate::dsp::true_peak::branch_dc_gains()
    }

    /// Return a reference to the prototype FIR coefficients (f64).
    pub fn fir_prototype_coefficients() -> &'static [f64] {
        crate::dsp::true_peak::prototype_coefficients()
    }

    /// Calculate the theoretical frequency response of the 64-tap prototype FIR filter
    /// at the given frequency (Hz) and sample rate (Hz).
    /// Returns `(magnitude_linear, phase_radians)`.
    pub fn fir_frequency_response(freq_hz: f32, sample_rate: f32) -> (f64, f64) {
        crate::dsp::true_peak::frequency_response(freq_hz, sample_rate)
    }

    /// Create a new limiter with full configuration.
    pub fn new_with_params(
        sample_rate: f32,
        lookahead_ms: f32,
        attack_ms: f32,
        release_ms: f32,
        ceiling_db: f32,
        soft_clip: bool, // backward compat: maps to LimiterMode
    ) -> Self {
        let mode = if soft_clip {
            LimiterMode::Saturate
        } else {
            LimiterMode::Transparent
        };
        Self::new_with_mode(
            sample_rate,
            lookahead_ms,
            attack_ms,
            release_ms,
            ceiling_db,
            mode,
        )
    }

    /// Full constructor with explicit [`LimiterMode`].
    pub fn new_with_mode(
        sample_rate: f32,
        lookahead_ms: f32,
        attack_ms: f32,
        release_ms: f32,
        ceiling_db: f32,
        mode: LimiterMode,
    ) -> Self {
        // Force the true-peak prototype to be designed *here*, on the control
        // thread, rather than on whichever thread first processes a sample.
        //
        // `prototype_coefficients` is a `OnceLock<Vec<f64>>` that runs a
        // 400-tap Kaiser window design and allocates. That is fine on a
        // control thread and a contract violation on an audio one — and with
        // the detector armed by default, "the audio thread" is where the first
        // sample of the first block would otherwise land. Constructing a
        // limiter is always a control-path operation, so this is the right
        // place to spend it.
        let _ = crate::dsp::true_peak::prototype_coefficients();

        let lookahead_secs = lookahead_ms / 1000.0;
        let lookahead_samples = ((lookahead_secs * sample_rate).round() as usize).max(1);
        let attack_secs = attack_ms / 1000.0;
        let release_secs = release_ms / 1000.0;

        let clamped_ceiling_db = if ceiling_db.is_finite() {
            ceiling_db.clamp(-60.0, 0.0)
        } else {
            -0.3
        };
        let ceiling_linear = 10.0_f32.powf(clamped_ceiling_db / 20.0);

        let attack_coeff = if attack_secs > 0.0 {
            (-1.0_f32 / (attack_secs * sample_rate)).exp()
        } else {
            0.0
        };
        let release_coeff = if release_secs > 0.0 {
            (-1.0_f32 / (release_secs * sample_rate)).exp()
        } else {
            0.0
        };

        // The audio delay line must hold the lookahead window *plus* the FIR
        // detector's own group delay when `Fir4x` is active — which it is by
        // default. Sizing it from `lookahead_samples` alone is what this used
        // to do, and it was only ever safe because the constructor hard-coded
        // `SamplePeak` while the field's default said otherwise. Arming the
        // detector made `read_pos` index before the start of the line.
        //
        // `rebuild_buffers` has always sized from `audio_delay_samples()`; this
        // now agrees with it, and `buffer_delay_len` below is the single place
        // both take the figure from.
        let true_peak_mode = TruePeakMode::default();
        let detector_delay = match true_peak_mode {
            TruePeakMode::SamplePeak => 0,
            TruePeakMode::Fir4x => crate::dsp::true_peak::detector_delay_samples(),
        };
        let buf_len = (lookahead_samples + detector_delay + 1).next_power_of_two();
        // Sizing invariant is lookahead + detector + 2 entries
        let peak_len = lookahead_samples + 2;

        let sr_f64 = (sample_rate as f64).max(1000.0);
        let init_svf = |freq_hz: f64| {
            let mut f = SvfFilter::new(sr_f64);
            f.set_params(freq_hz, std::f64::consts::FRAC_1_SQRT_2);
            f
        };
        let xover_hz = 150.0f64;
        // Bass is slow: 4 ms of attack is still a quarter-cycle of a 60 Hz
        // tone, so the follower's gain is effectively constant across the
        // waveform it scales. 150 ms of release lets a kick's envelope fall
        // back without pumping the sustained bass line underneath it.
        let bass_env_att_coeff = (-1.0_f64 / (0.004 * sr_f64)).exp();
        let bass_env_rel_coeff = (-1.0_f64 / (0.090 * sr_f64)).exp();
        let bass_low_hold_samples = ((0.020 * sr_f64).round() as usize).max(1);
        let bass_gain_att_coeff = (-1.0_f64 / (0.012 * sr_f64)).exp();
        let bass_high_yield_att_coeff = (-1.0_f64 / (0.350 * sr_f64)).exp();
        let bass_high_yield_rel_coeff = (-1.0_f64 / (0.800 * sr_f64)).exp();

        Self {
            ceiling_linear,
            attack_secs,
            release_secs,
            lookahead_secs,
            lookahead_samples,
            sample_rate,
            mode,
            true_peak_mode,
            enabled: true,
            delay_lines: std::array::from_fn(|_| vec![0.0; buf_len]),
            delay_write_pos: 0,
            monotonic_deque: std::collections::VecDeque::with_capacity(peak_len),
            link_deques: std::array::from_fn(|_| {
                std::collections::VecDeque::with_capacity(peak_len)
            }),
            sample_counter: 0,
            current_gain: 1.0,
            channel_gains: [1.0; crate::buffer::MAX_CHANNELS],
            attack_coeff,
            release_coeff,
            stereo_link: 1.0,
            fast_release_coeff: (-1.0_f32 / (0.020 * sample_rate)).exp(),
            slow_release_coeff: (-1.0_f32 / (0.250 * sample_rate)).exp(),
            rms_history: 0.0,
            rms_coeff: 1.0 - (-1.0_f32 / (0.050 * sample_rate)).exp(),
            fir_meters: std::array::from_fn(|_| TruePeakMeter::new()),
            saturate_prev_x: [0.0; crate::buffer::MAX_CHANNELS],
            bass_xover1: std::array::from_fn(|_| init_svf(xover_hz)),
            bass_xover_lp2: std::array::from_fn(|_| init_svf(xover_hz)),
            bass_xover_hp2: std::array::from_fn(|_| init_svf(xover_hz)),
            bass_low_gain: 1.0,
            bass_low_env: 0.0,
            bass_low_hold_left: 0,
            bass_low_hold_samples,
            bass_high_env: 0.0,
            bass_env_att_coeff,
            bass_env_rel_coeff,
            bass_gain_att_coeff,
            bass_priority_db: 0.0,
            bass_min_high_yield_linear: 1.0,
            bass_dense_min_high_yield_linear: 1.0,
            bass_high_yield_gain: 1.0,
            bass_high_yield_att_coeff,
            bass_high_yield_rel_coeff,
            max_true_peak: 0.0,
            max_sample_peak: 0.0,
            nan_substitutions: 0,
            deque_resets: 0,
        }
    }

    /// Create a new limiter with sensible defaults.
    ///
    /// Defaults:
    /// - lookahead = 5 ms
    /// - attack    = 0.5 ms  (near-instant — envelope scan does the heavy lifting)
    /// - release   = 100 ms
    /// - ceiling   = -0.3 dBFS
    pub fn new(sample_rate: f32) -> Self {
        Self::new_with_params(sample_rate, 5.0, 0.5, 100.0, -0.3, false)
    }

    // ── Configuration setters ─────────────────────────────────────────────

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Current ceiling in dBFS (≤ 0).
    pub fn ceiling_db(&self) -> f32 {
        20.0 * self.ceiling_linear.max(1e-9).log10()
    }

    pub fn set_ceiling_db(&mut self, ceiling_db: f32) {
        let db = if ceiling_db.is_finite() {
            ceiling_db.clamp(-60.0, 0.0)
        } else {
            log::warn!("LookaheadLimiter: non-finite ceiling_db; using -0.3");
            -0.3
        };
        self.ceiling_linear = 10.0_f32.powf(db / 20.0);
    }

    /// Alias for backward compatibility.
    pub fn set_threshold_db(&mut self, threshold_db: f32) {
        self.set_ceiling_db(threshold_db);
    }

    pub fn set_attack(&mut self, attack_ms: f32) {
        if !attack_ms.is_finite() || attack_ms <= 0.0 {
            log::warn!(
                "LookaheadLimiter: invalid attack {} ms; clamping to 0.1 ms",
                attack_ms
            );
            self.attack_secs = 0.0001;
        } else {
            self.attack_secs = attack_ms / 1000.0;
        }
        self.attack_coeff = (-1.0_f32 / (self.attack_secs * self.sample_rate)).exp();
    }

    /// Attack time in milliseconds, recovered from `attack_secs`.
    ///
    /// Reported for settings read-back. This is the value after
    /// [`Self::set_attack`]'s clamp, so it reflects what the limiter is
    /// actually doing rather than what was requested.
    pub fn attack_ms(&self) -> f32 {
        self.attack_secs * 1000.0
    }

    pub fn set_release(&mut self, release_ms: f32) {
        if !release_ms.is_finite() || release_ms <= 0.0 {
            log::warn!(
                "LookaheadLimiter: invalid release {} ms; clamping to 1 ms",
                release_ms
            );
            self.release_secs = 0.001;
        } else {
            self.release_secs = release_ms / 1000.0;
        }
        self.release_coeff = (-1.0_f32 / (self.release_secs * self.sample_rate)).exp();
    }

    /// Set the predictive lookahead window in milliseconds.
    ///
    /// This is the **only** setter that has to rebuild the delay lines, so it
    /// is also the only one that is allowed to flush them. The player sends the
    /// whole limiter bundle (`lookahead`, `attack`, `release`, `ceiling`, peak
    /// mode) on every slider drag, and every one of those bundles used to arrive
    /// here — `rebuild_buffers` zeroed the delay lines and reset the gain, so a
    /// ceiling drag put a ~6 ms hole in a steady stream (measured: 290 silent
    /// samples at 48 kHz). A setting that did not change must not touch the
    /// audio path, so an unchanged lookahead returns immediately.
    pub fn set_lookahead(&mut self, ms: f32) {
        let ms = if ms.is_finite() { ms } else { 5.0 };
        let ms = ms.clamp(0.1, 100.0);
        let secs = ms / 1000.0;
        let samples = ((secs * self.sample_rate).round() as usize).max(1);
        if samples == self.lookahead_samples && !self.delay_lines[0].is_empty() {
            self.lookahead_secs = secs;
            return;
        }
        self.lookahead_secs = secs;
        self.rebuild_buffers();
    }

    /// Release time constant in milliseconds (the limiter's tail: how long
    /// gain reduction decays after the signal stops). Exposed for the DSP
    /// graph latency/tail model (spec §19).
    pub fn release_ms(&self) -> f32 {
        self.release_secs * 1000.0
    }

    /// Group delay this limiter adds, in milliseconds.
    ///
    /// The lookahead window plus, when the true-peak detector is armed, the
    /// 4× FIR's own group delay. Published because `engine-plan`'s latency
    /// veto reserves exactly this much of the budget before judging a
    /// resampler tier, and a root-crate drift-guard test asserts the two
    /// figures still agree.
    pub fn latency_ms(&self) -> f32 {
        self.audio_delay_samples() as f32 / self.sample_rate.max(1.0) * 1000.0
    }

    /// Set the limiter/saturation mode.
    pub fn set_mode(&mut self, mode: LimiterMode) {
        if self.mode != mode && mode == LimiterMode::BassSafe {
            for f in &mut self.bass_xover1 {
                f.reset();
            }
            for f in &mut self.bass_xover_lp2 {
                f.reset();
            }
            for f in &mut self.bass_xover_hp2 {
                f.reset();
            }
            self.bass_low_gain = 1.0;
            self.bass_low_env = 0.0;
            self.bass_low_hold_left = 0;
            self.bass_high_env = 0.0;
            self.bass_high_yield_gain = 1.0;
        }
        self.mode = mode;
    }

    /// Tell the `BassSafe` stage how much positive Bass Shelf boost the EQ is
    /// currently applying, so heavy boosts on hot masters can trade a small,
    /// non-pumping amount of upper-band headroom for deeper bass punch.
    pub fn set_bass_priority_db(&mut self, gain_db: f32) {
        let db = if gain_db.is_finite() {
            gain_db.clamp(0.0, 30.0) as f64
        } else {
            0.0
        };
        self.bass_priority_db = db;
        // Bound how much sustained bass can pull down vocals. The final
        // peak limiter still owns the ceiling when both bands are hot.
        // Start reserving room before the kick hits the low-band ceiling.
        // The old +12 dB threshold left most of the normal slider travel
        // pushing against the same ceiling on loud recordings. Only yield
        // when the low envelope actually needs the room (see below).
        let boost = (db - 2.0).max(0.0);
        // Leave sparse mixes almost untouched, even with sustained sub-bass.
        let max_yield_db = (boost * 0.05 + (db - 12.0).max(0.0) * 0.20).min(3.0);
        self.bass_min_high_yield_linear = 10.0_f64.powf(-max_yield_db / 20.0);
        // Keep reserve growing on dense mixes even beyond the normal range.
        let dense_yield_db = (boost * 0.25 + (boost * 0.375).min(2.25)).min(7.5);
        self.bass_dense_min_high_yield_linear = 10.0_f64.powf(-dense_yield_db / 20.0);
    }

    /// Current limiter/saturation mode.
    pub fn mode(&self) -> LimiterMode {
        self.mode
    }

    /// Stereo link ratio `0.0` (independent channel processing) to `1.0`
    /// (fully linked). `1.0` is the default.
    ///
    /// Linked is the default because it is the only correct choice for a
    /// stereo master: one gain for both channels preserves the image, and a
    /// per-channel gain is a level difference in disguise. Unlinked is right
    /// when the channels are genuinely independent — a dual-mono render, or a
    /// deliberately mismatched pair.
    pub fn stereo_link(&self) -> f32 {
        self.stereo_link
    }

    /// Set stereo link ratio `0.0` to `1.0`.
    /// Set the stereo link ratio. See [`Self::stereo_link`].
    ///
    /// The per-channel detectors are reset on any change, because a deque
    /// that has not been maintained holds a window of peaks from whenever it
    /// was last used — blending that into a gain would be a step, and a step
    /// is the one thing a limiter must never produce.
    pub fn set_stereo_link(&mut self, link: f32) {
        let link = link.clamp(0.0, 1.0);
        if link != self.stereo_link {
            for deque in &mut self.link_deques {
                deque.clear();
            }
        }
        self.stereo_link = link;
    }

    /// Backward-compat API: maps `true` → `Saturate`, `false` → `Transparent`.
    pub fn set_soft_clip(&mut self, soft_clip: bool) {
        self.mode = if soft_clip {
            LimiterMode::Saturate
        } else {
            LimiterMode::Transparent
        };
    }

    /// Enable or disable the true-peak FIR oversampling detector.
    ///
    /// When `TruePeakMode::Fir4x` is active, the peak detector runs a
    /// 4× polyphase FIR upsampler before computing the envelope maximum —
    /// the BS.1770-5 Annex 2 *definition* of the inter-sample peak. The
    /// filter is the engine prototype documented in
    /// [`crate::dsp::true_peak`] (a Kaiser design meeting the Annex 2 filter
    /// criteria, not the published 48-tap table), so the result is a faithful
    /// estimate, not a certified Annex 2 meter.
    ///
    /// **Note:** The old `true_peak_enabled = true` mode used 4× linear
    /// interpolation, which is not inter-sample-accurate at all. The FIR
    /// mode is a strict improvement; see the module above for its exact
    /// conformance status.
    pub fn set_true_peak_mode(&mut self, mode: TruePeakMode) {
        if self.true_peak_mode == mode {
            return;
        }
        self.true_peak_mode = mode;
        // The FIR detector's group delay changes the audio delay line length,
        // so rebuild the lookahead buffers (see `audio_delay_samples`).
        self.rebuild_buffers();
    }

    /// Backward-compat: `enable_true_peak(true)` → `Fir4x`, `false` → `SamplePeak`.
    pub fn enable_true_peak(&mut self, enabled: bool) {
        self.set_true_peak_mode(if enabled {
            TruePeakMode::Fir4x
        } else {
            TruePeakMode::SamplePeak
        });
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether true-peak detection is currently active.
    pub fn true_peak_enabled(&self) -> bool {
        self.true_peak_mode == TruePeakMode::Fir4x
    }

    /// The configured predictive lookahead window in samples (the rolling
    /// future-peak scan), excluding the detector's own group delay.
    pub fn lookahead_window_samples(&self) -> usize {
        self.lookahead_samples
    }

    /// The configured predictive lookahead window in milliseconds.
    pub fn lookahead_window_ms(&self) -> f32 {
        self.lookahead_samples as f32 / self.sample_rate.max(1.0) * 1000.0
    }

    /// Total audio delay in samples (lookahead window + FIR detector group
    /// delay when the FIR true-peak detector is active).
    pub fn lookahead_samples(&self) -> usize {
        self.audio_delay_samples()
    }

    /// The peak-detection mode currently in force.
    pub fn true_peak_mode(&self) -> TruePeakMode {
        self.true_peak_mode
    }

    /// The configured lookahead window, in milliseconds — *not* the limiter's
    /// total group delay.
    ///
    /// Those are different numbers: the audio delay line also carries the FIR
    /// detector's own 50 samples when true-peak detection is armed, and
    /// [`Self::detector_delay_ms`] reports those separately. This accessor used
    /// to return the total, and every consumer then added
    /// `detector_delay_ms()` on top — so `latency_report` counted the detector
    /// twice, and the reported total was 1.04 ms over the truth. Invisible
    /// while the detector was disarmed by default; visible the moment it was
    /// armed, which is why it is fixed here rather than papered over in the
    /// report.
    pub fn lookahead_ms(&self) -> f32 {
        if self.enabled {
            self.lookahead_samples as f32 / self.sample_rate.max(1.0) * 1000.0
        } else {
            0.0
        }
    }

    // ── Core processing ───────────────────────────────────────────────────

    /// Process a stereo sample pair through the lookahead limiter (f32).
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

        let in_s = [left, right];
        let mut out_s = [0.0f64; 2];
        self.process_sample_multichannel(&in_s, &mut out_s);
        (out_s[0], out_s[1])
    }

    /// Process a single multichannel frame in native f64 precision.
    /// Computes the max peak across all input channels, applies identical
    /// lookahead gain reduction to preserve spatial imaging, and writes
    /// delayed, gain-scaled samples to `out_samples`.
    #[inline]
    pub fn process_sample_multichannel(&mut self, in_samples: &[f64], out_samples: &mut [f64]) {
        let ch = in_samples
            .len()
            .min(out_samples.len())
            .min(crate::buffer::MAX_CHANNELS);
        if ch == 0 {
            return;
        }
        if !self.enabled {
            out_samples[..ch].copy_from_slice(&in_samples[..ch]);
            return;
        }

        // ── 1. Sanitize input and compute current multichannel peak ──────
        let mut sample_peak = 0.0f32;
        let mut fir_peak = 0.0f32;
        let mut clean_in = [0.0f64; crate::buffer::MAX_CHANNELS];
        // Per-channel peak for this sample, computed once and reused by the
        // unlinked gain path below.
        let mut channel_peaks = [0.0f32; crate::buffer::MAX_CHANNELS];

        for i in 0..ch {
            // `is_finite`, not `is_nan`. An infinite sample latches
            // `TruePeakMeter::max_abs = Inf` permanently (nothing ever flushes
            // it), which drives `desired_gain = ceiling / Inf = 0` forever —
            // and then `delayed * 0.0` yields `Inf * 0 = NaN`, which survives
            // `clamp` because Rust's `clamp` returns NaN for NaN input. So the
            // substitution has to catch infinities too, not just NaN.
            let s = if !in_samples[i].is_finite() {
                // Latch, do not log. This runs once per sample per channel
                // on the audio path: a `log::error!` here is a format, an
                // allocation and a logger lock for every bad sample of every
                // block, and a malformed source would emit them by the
                // million. `NaNSubstitutions` is read back by the control
                // thread, which owns the log line.
                self.nan_substitutions = self.nan_substitutions.saturating_add(1);
                0.0
            } else {
                in_samples[i]
            };
            clean_in[i] = s;
        }

        if self.mode == LimiterMode::BassSafe {
            self.apply_bass_safe_split(&mut clean_in, ch);
        }

        for i in 0..ch {
            let s = clean_in[i];
            sample_peak = sample_peak.max(s.abs() as f32);
            // Keep each channel's peak. The unlinked (per-channel) gain path
            // below reuses these instead of re-running the FIR, which would
            // advance the polyphase buffer a second time for the same sample.
            channel_peaks[i] = match self.true_peak_mode {
                TruePeakMode::SamplePeak => s.abs() as f32,
                TruePeakMode::Fir4x => {
                    let p = self.fir_meters[i].process_sample(s) as f32;
                    fir_peak = fir_peak.max(p);
                    p
                }
            };
        }

        let input_peak = match self.true_peak_mode {
            TruePeakMode::SamplePeak => sample_peak,
            TruePeakMode::Fir4x => fir_peak,
        };

        self.max_sample_peak = self.max_sample_peak.max(sample_peak);
        if self.true_peak_mode == TruePeakMode::Fir4x {
            self.max_true_peak = self.max_true_peak.max(input_peak);
        }

        // ── 2. Update Monotonic Deque for O(1) Sliding-Window Maximum ─────
        let cur_idx = self.sample_counter;
        self.sample_counter = self.sample_counter.wrapping_add(1);

        while let Some(&(_, val)) = self.monotonic_deque.back() {
            if val <= input_peak {
                self.monotonic_deque.pop_back();
            } else {
                break;
            }
        }
        if self.monotonic_deque.len() < self.monotonic_deque.capacity() {
            self.monotonic_deque.push_back((cur_idx, input_peak));
        } else {
            // Same reasoning as the NaN case above: this is a per-block
            // invariant check on the audio thread. Count it; let the control
            // thread decide it was worth a log line.
            self.deque_resets = self.deque_resets.saturating_add(1);
            self.monotonic_deque.clear();
            self.monotonic_deque.push_back((cur_idx, input_peak));
        }

        let window_start = cur_idx.saturating_sub(self.lookahead_samples);
        while let Some(&(idx, _)) = self.monotonic_deque.front() {
            if idx < window_start {
                self.monotonic_deque.pop_front();
            } else {
                break;
            }
        }

        let future_max_peak = self
            .monotonic_deque
            .front()
            .map(|&(_, v)| v)
            .unwrap_or(input_peak);

        // Track RMS history for program-dependent release in mastering mode
        self.rms_history += self.rms_coeff * (input_peak - self.rms_history);

        // ── 3. Compute desired gain from future peak ───────────────────────
        // In `BassSafe` mode `apply_bass_safe_split` has already held the low
        // band at a budget sized to leave the mids alone, so the broadband
        // gain here is a net under the tightrope, not the act. Raising its
        // threshold to 1.22c is deliberate: its 0.5 ms attack is fast relative
        // to a bass cycle, so engaging it on bass-dominated material *is* a
        // distortion source (measured −52 dB versus −62 dB when it stays
        // idle). Letting the smooth sample-domain knee below absorb the small
        // residual keeps the bass clean; the broadband limiter is left for
        // what it is good at — genuinely over-ceiling material.
        let lookahead_ceiling = if self.mode == LimiterMode::BassSafe {
            self.ceiling_linear * 1.22
        } else {
            self.ceiling_linear
        };
        let desired_gain = if future_max_peak > lookahead_ceiling {
            lookahead_ceiling / future_max_peak
        } else {
            1.0
        };

        // ── 4. Smooth gain (attack when reducing, release when recovering) ─
        if desired_gain < self.current_gain {
            let eff_attack = match self.mode {
                LimiterMode::Safety => (-1.0_f32 / (0.00005 * self.sample_rate)).exp(),
                _ => self.attack_coeff,
            };
            self.current_gain = desired_gain + (self.current_gain - desired_gain) * eff_attack;
        } else {
            let eff_release = if self.mode == LimiterMode::Mastering {
                // Program-dependent dual-stage release:
                // Fast recovery for isolated transients; slow recovery for sustained program level.
                let crest = (input_peak - self.rms_history).max(0.0);
                let blend = (crest * 3.0).clamp(0.0, 1.0);
                self.fast_release_coeff * blend + self.slow_release_coeff * (1.0 - blend)
            } else if self.mode == LimiterMode::BassSafe {
                // Fast transient recovery for any residual crest after split-band bass control.
                self.fast_release_coeff
            } else {
                self.release_coeff
            };
            self.current_gain = desired_gain + (self.current_gain - desired_gain) * eff_release;
        }
        self.current_gain = crate::buffer::flush_denormal(self.current_gain);
        self.current_gain = self.current_gain.clamp(0.0, 1.0);

        // ── 4b. Unlinked gain, blended by `stereo_link` ────────────────────
        //
        // `stereo_link == 1.0` (the default) is a single float compare and
        // nothing else: the linked gain above is used unmodified, so the
        // default configuration is bit-identical to a limiter that has no
        // stereo-link control at all.
        let link = self.stereo_link.clamp(0.0, 1.0);
        if link < 1.0 {
            // Each channel gets its own sliding-window maximum, smoothed into
            // `self.channel_gains` — persistent state, so the one-pole actually
            // integrates across samples. At `link == 0` this is the whole gain;
            // between 0 and 1 the two are blended, so the control is continuous
            // rather than a switch that pops.
            // Indexed rather than `iter_mut()`: holding an `iter_mut()` borrow of
            // `self.channel_gains` across `self.push_link_deque(...)` — a
            // `&mut self` method — is a double mutable borrow of `self`. Read
            // the previous gain by value, do the `self` work, then write the
            // field last.
            for i in 0..ch {
                // Reuse the peak already computed in step 3. Calling
                // `channel_peak` here would advance `fir_meters[i]` a SECOND
                // time for this sample (step 3 already did, for the linked
                // gain), pushing every sample into the polyphase buffer twice:
                // the interpolated peak was wrong, and the effective detector
                // group delay was halved, so the unlinked detector ran ~25
                // samples ahead against the 50-sample allowance.
                let ch_peak = match self.true_peak_mode {
                    TruePeakMode::SamplePeak => clean_in[i].abs() as f32,
                    TruePeakMode::Fir4x => channel_peaks[i],
                };
                self.push_link_deque(i, ch_peak, cur_idx);
                let window_max = self.link_deques[i]
                    .front()
                    .map(|&(_, v)| v)
                    .unwrap_or(ch_peak);
                let desired = if window_max > self.ceiling_linear {
                    self.ceiling_linear / window_max
                } else {
                    1.0
                };
                // The linked gain is already smoothed; smooth this one the
                // same way so the blend between them is not a step. `prev` is
                // the *persisted* gain for this channel, which is the whole
                // point: it is what makes this a one-pole filter rather than a
                // per-sample recomputation.
                let prev = self.channel_gains[i];
                let coeff = if desired < prev {
                    self.attack_coeff
                } else {
                    self.release_coeff
                };
                let smoothed = desired + (prev - desired) * coeff;
                self.channel_gains[i] = crate::buffer::flush_denormal(smoothed).clamp(0.0, 1.0);
            }
        }

        // ── 5. Read from delay lines & write new input ────────────────────
        let delay_len = self.delay_lines[0].len();
        let read_pos =
            (self.delay_write_pos + delay_len - self.audio_delay_samples()) & (delay_len - 1);
        let c = self.ceiling_linear as f64;

        for i in 0..ch {
            let delayed = self.delay_lines[i][read_pos];
            let write_sample = if self.mode == LimiterMode::ClipperLimiter {
                // Gentle soft-clipper pre-limiter to shave peak crests
                let thresh = self.ceiling_linear as f64;
                let abs_s = clean_in[i].abs();
                if abs_s > thresh {
                    let sign = clean_in[i].signum();
                    let excess = abs_s - thresh;
                    sign * (thresh + (excess * 0.5).tanh() * (thresh * 0.2))
                } else {
                    clean_in[i]
                }
            } else {
                clean_in[i]
            };
            self.delay_lines[i][self.delay_write_pos] = write_sample;
            let gain = if link < 1.0 {
                (self.current_gain * link + self.channel_gains[i] * (1.0 - link)) as f64
            } else {
                self.current_gain as f64
            };
            let mut out = delayed * gain;
            match self.mode {
                LimiterMode::Transparent
                | LimiterMode::Safety
                | LimiterMode::Mastering
                | LimiterMode::ClipperLimiter => {
                    // These modes hold the whole programme under the ceiling
                    // with the lookahead gain, so this clamp is a guard that
                    // should never engage; keeping it a hard clamp is what
                    // makes the ceiling exactly the ceiling. A soft knee here
                    // would land a limited programme a tenth of a dB under a
                    // ceiling the UI promised.
                    out = out.clamp(-c, c);
                }
                LimiterMode::BassSafe => {
                    // The split leaves a small residual where the two bands sum
                    // over the ceiling. Shaping that smoothly is the difference
                    // between a fraction of a dB of correction and clipping the
                    // loudest part of every bass note.
                    out = Self::ceiling_knee_sample(out, c);
                }
                LimiterMode::Saturate => {
                    out = self.soft_clip_sample_adaa(i, out);
                }
            }
            out_samples[i] = out;
        }
        self.delay_write_pos = (self.delay_write_pos + 1) & (delay_len - 1);
    }

    /// Fast stereo path for `stereo_link >= 1.0` and non-saturate modes
    /// (including `BassSafe`). Kept semantically identical to
    /// `process_sample_multichannel`, while avoiding per-sample `[f64; 8]`
    /// scratch copies, channel loops, and `TruePeakKernel` lookups.
    #[inline(always)]
    fn process_stereo_linked_f64(
        &mut self,
        left: f64,
        right: f64,
        kernel: crate::dsp::true_peak::TruePeakKernel,
        safety_attack: f32,
    ) -> (f64, f64) {
        let mut l = if left.is_finite() {
            left
        } else {
            self.nan_substitutions = self.nan_substitutions.saturating_add(1);
            0.0
        };
        let mut r = if right.is_finite() {
            right
        } else {
            self.nan_substitutions = self.nan_substitutions.saturating_add(1);
            0.0
        };

        if self.mode == LimiterMode::BassSafe {
            self.apply_bass_safe_stereo(&mut l, &mut r);
        }

        let sample_peak = (l.abs() as f32).max(r.abs() as f32);
        let input_peak = match self.true_peak_mode {
            TruePeakMode::SamplePeak => sample_peak,
            TruePeakMode::Fir4x => {
                let p0 = self.fir_meters[0].process_sample_with_kernel(l, kernel) as f32;
                let p1 = self.fir_meters[1].process_sample_with_kernel(r, kernel) as f32;
                let p = p0.max(p1);
                self.max_true_peak = self.max_true_peak.max(p);
                p
            }
        };
        self.max_sample_peak = self.max_sample_peak.max(sample_peak);

        let cur_idx = self.sample_counter;
        self.sample_counter = self.sample_counter.wrapping_add(1);

        while let Some(&(_, val)) = self.monotonic_deque.back() {
            if val <= input_peak {
                self.monotonic_deque.pop_back();
            } else {
                break;
            }
        }
        if self.monotonic_deque.len() < self.monotonic_deque.capacity() {
            self.monotonic_deque.push_back((cur_idx, input_peak));
        } else {
            self.deque_resets = self.deque_resets.saturating_add(1);
            self.monotonic_deque.clear();
            self.monotonic_deque.push_back((cur_idx, input_peak));
        }

        let window_start = cur_idx.saturating_sub(self.lookahead_samples);
        while let Some(&(idx, _)) = self.monotonic_deque.front() {
            if idx < window_start {
                self.monotonic_deque.pop_front();
            } else {
                break;
            }
        }

        let future_max_peak = self
            .monotonic_deque
            .front()
            .map(|&(_, v)| v)
            .unwrap_or(input_peak);

        self.rms_history += self.rms_coeff * (input_peak - self.rms_history);

        let lookahead_ceiling = if self.mode == LimiterMode::BassSafe {
            self.ceiling_linear * 1.22
        } else {
            self.ceiling_linear
        };
        let desired_gain = if future_max_peak > lookahead_ceiling {
            lookahead_ceiling / future_max_peak
        } else {
            1.0
        };

        if desired_gain < self.current_gain {
            self.current_gain = desired_gain + (self.current_gain - desired_gain) * safety_attack;
        } else {
            let eff_release = if self.mode == LimiterMode::Mastering {
                let crest = (input_peak - self.rms_history).max(0.0);
                let blend = (crest * 3.0).clamp(0.0, 1.0);
                self.fast_release_coeff * blend + self.slow_release_coeff * (1.0 - blend)
            } else if self.mode == LimiterMode::BassSafe {
                self.fast_release_coeff
            } else {
                self.release_coeff
            };
            self.current_gain = desired_gain + (self.current_gain - desired_gain) * eff_release;
        }
        self.current_gain = crate::buffer::flush_denormal(self.current_gain).clamp(0.0, 1.0);

        let delay_len = self.delay_lines[0].len();
        let read_pos =
            (self.delay_write_pos + delay_len - self.audio_delay_samples()) & (delay_len - 1);
        let c = self.ceiling_linear as f64;
        let gain = self.current_gain as f64;

        let delayed_l = self.delay_lines[0][read_pos];
        let delayed_r = self.delay_lines[1][read_pos];
        if self.mode == LimiterMode::ClipperLimiter {
            let clip = |s: f64| {
                let abs_s = s.abs();
                if abs_s > c {
                    s.signum() * (c + ((abs_s - c) * 0.5).tanh() * (c * 0.2))
                } else {
                    s
                }
            };
            self.delay_lines[0][self.delay_write_pos] = clip(l);
            self.delay_lines[1][self.delay_write_pos] = clip(r);
        } else {
            self.delay_lines[0][self.delay_write_pos] = l;
            self.delay_lines[1][self.delay_write_pos] = r;
        }
        self.delay_write_pos = (self.delay_write_pos + 1) & (delay_len - 1);

        let raw_l = delayed_l * gain;
        let raw_r = delayed_r * gain;
        if self.mode == LimiterMode::BassSafe {
            (
                Self::ceiling_knee_sample(raw_l, c),
                Self::ceiling_knee_sample(raw_r, c),
            )
        } else {
            (raw_l.clamp(-c, c), raw_r.clamp(-c, c))
        }
    }

    /// Process a block of stereo frames in place. Hoists the enabled check
    /// and true-peak kernel lookup out of the per-frame loop.
    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let n = left.len().min(right.len());
        if self.stereo_link.clamp(0.0, 1.0) >= 1.0 && self.mode != LimiterMode::Saturate {
            let kernel = crate::dsp::true_peak::TruePeakKernel::resolve();
            let safety_attack = if self.mode == LimiterMode::Safety {
                (-1.0_f32 / (0.00005 * self.sample_rate)).exp()
            } else {
                self.attack_coeff
            };
            for i in 0..n {
                let (ol, or_) = self.process_stereo_linked_f64(
                    left[i] as f64,
                    right[i] as f64,
                    kernel,
                    safety_attack,
                );
                left[i] = ol as f32;
                right[i] = or_ as f32;
            }
            return;
        }
        for i in 0..n {
            let (ol, or_) = self.process_f64(left[i] as f64, right[i] as f64);
            left[i] = ol as f32;
            right[i] = or_ as f32;
        }
    }

    /// Process a block of interleaved multichannel frames in place.
    #[inline]
    pub fn process_block_multichannel(&mut self, interleaved: &mut [f32], channels: usize) {
        if !self.enabled || channels == 0 {
            return;
        }
        let ch = channels.min(crate::buffer::MAX_CHANNELS);
        let n = interleaved.len() / channels;
        let mut in_s = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut out_s = [0.0f64; crate::buffer::MAX_CHANNELS];

        for i in 0..n {
            let base = i * channels;
            for c in 0..ch {
                in_s[c] = interleaved[base + c] as f64;
            }
            self.process_sample_multichannel(&in_s[..ch], &mut out_s[..ch]);
            for c in 0..ch {
                interleaved[base + c] = out_s[c] as f32;
            }
        }
    }

    /// Process a block of stereo frames in native f64 precision. Hoists the
    /// enabled check and true-peak kernel lookup out of the per-frame loop.
    #[inline]
    pub fn process_block_f64(&mut self, left: &mut [f64], right: &mut [f64]) {
        if !self.enabled {
            return;
        }
        let n = left.len().min(right.len());
        if self.stereo_link.clamp(0.0, 1.0) >= 1.0 && self.mode != LimiterMode::Saturate {
            let kernel = crate::dsp::true_peak::TruePeakKernel::resolve();
            let safety_attack = if self.mode == LimiterMode::Safety {
                (-1.0_f32 / (0.00005 * self.sample_rate)).exp()
            } else {
                self.attack_coeff
            };
            for i in 0..n {
                let (ol, or_) =
                    self.process_stereo_linked_f64(left[i], right[i], kernel, safety_attack);
                left[i] = ol;
                right[i] = or_;
            }
            return;
        }
        for i in 0..n {
            let (ol, or_) = self.process_f64(left[i], right[i]);
            left[i] = ol;
            right[i] = or_;
        }
    }

    /// Process an audio frame (alternative API).
    pub fn process_frame(&mut self, frame: &mut AudioFrame) {
        let ch = (frame.num_channels as usize).clamp(1, crate::buffer::MAX_CHANNELS);
        let mut in_s = [0.0f64; crate::buffer::MAX_CHANNELS];
        for (slot, v) in in_s.iter_mut().zip(frame.channels.iter()).take(ch) {
            *slot = *v as f64;
        }
        let mut out_s = [0.0f64; crate::buffer::MAX_CHANNELS];
        self.process_sample_multichannel(&in_s[..ch], &mut out_s[..ch]);
        for (slot, v) in frame.channels.iter_mut().zip(out_s.iter()).take(ch) {
            *slot = *v as f32;
        }
    }

    /// Flush the lookahead delay tail.
    ///
    /// The audio path is delayed by `Self::audio_delay_samples` input
    /// samples, so after the final real sample has been fed the delay line
    /// still holds that many unemitted samples.  Feeding the same number of
    /// silence samples advances the write pointer far enough to release them
    /// in order.  Returns the emitted tail as stereo pairs.
    pub fn flush(&mut self) -> Vec<(f32, f32)> {
        if !self.enabled {
            return Vec::new();
        }
        let tail = self.audio_delay_samples();
        let mut out = Vec::with_capacity(tail);
        for _ in 0..tail {
            let (l, r) = self.process_f64(0.0, 0.0);
            out.push((l as f32, r as f32));
        }
        out
    }

    /// Flush the lookahead delay tail for multichannel streams.
    pub fn flush_multichannel(&mut self, channels: usize) -> Vec<f32> {
        if !self.enabled || channels == 0 {
            return Vec::new();
        }
        let ch = channels.min(crate::buffer::MAX_CHANNELS);
        let tail = self.audio_delay_samples();
        let mut out = Vec::with_capacity(tail * channels);
        let in_silence = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut out_s = [0.0f64; crate::buffer::MAX_CHANNELS];
        for _ in 0..tail {
            self.process_sample_multichannel(&in_silence[..ch], &mut out_s[..ch]);
            out.extend(out_s[..ch].iter().map(|&v| v as f32));
            out.resize(out.len() + (channels - ch), 0.0);
        }
        out
    }

    // ── Metering ──────────────────────────────────────────────────────────

    /// Gain reduction in dB (always ≤ 0).
    pub fn gain_reduction_db(&self) -> f32 {
        let effective = if self.mode == LimiterMode::BassSafe {
            self.current_gain.min(self.bass_low_gain as f32)
        } else {
            self.current_gain
        };
        if effective > 0.0 {
            (20.0 * effective.log10()).max(-60.0)
        } else {
            -60.0
        }
    }

    /// Current linear gain.
    pub fn current_gain(&self) -> f32 {
        self.current_gain
    }

    /// Maximum true-peak observed since last `reset_peak_meters()`, in dBTP.
    /// NaN input samples this limiter has substituted with silence.
    ///
    /// Read by the control thread; see [`Self::nan_substitutions`].
    pub fn nan_substitutions(&self) -> u32 {
        self.nan_substitutions
    }

    /// Times the sliding-window peak deque hit its capacity invariant.
    ///
    /// Read by the control thread. See [`Self::deque_resets`].
    pub fn deque_resets(&self) -> u32 {
        self.deque_resets
    }

    /// Maximum true peak observed, in dBTP.
    pub fn max_true_peak_dbtp(&self) -> f32 {
        if self.max_true_peak > 0.0 {
            (20.0 * self.max_true_peak.log10()).max(-144.0)
        } else {
            -144.0
        }
    }

    /// Maximum sample peak observed since last `reset_peak_meters()`, in dBFS.
    pub fn max_sample_peak_db(&self) -> f32 {
        if self.max_sample_peak > 0.0 {
            (20.0 * self.max_sample_peak.log10()).max(-144.0)
        } else {
            -144.0
        }
    }

    /// Reset peak meters.
    pub fn reset_peak_meters(&mut self) {
        self.max_true_peak = 0.0;
        self.max_sample_peak = 0.0;
    }

    // ── State management ──────────────────────────────────────────────────

    pub fn reset(&mut self) {
        for line in &mut self.delay_lines {
            line.fill(0.0);
        }
        self.delay_write_pos = 0;
        self.monotonic_deque.clear();
        for deque in &mut self.link_deques {
            deque.clear();
        }
        self.sample_counter = 0;
        self.current_gain = 1.0;
        self.channel_gains = [1.0; crate::buffer::MAX_CHANNELS];
        for meter in &mut self.fir_meters {
            meter.reset();
        }
        self.saturate_prev_x.fill(0.0);
        for f in &mut self.bass_xover1 {
            f.reset();
        }
        for f in &mut self.bass_xover_lp2 {
            f.reset();
        }
        for f in &mut self.bass_xover_hp2 {
            f.reset();
        }
        self.bass_low_gain = 1.0;
        self.bass_low_env = 0.0;
        self.bass_low_hold_left = 0;
        self.bass_high_env = 0.0;
        self.bass_high_yield_gain = 1.0;
        self.max_true_peak = 0.0;
        self.max_sample_peak = 0.0;
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.rebuild_buffers();
        self.attack_coeff = (-1.0_f32 / (self.attack_secs * self.sample_rate)).exp();
        self.release_coeff = (-1.0_f32 / (self.release_secs * self.sample_rate)).exp();
        let sr_f64 = (sample_rate as f64).max(1000.0);
        let q_bw = std::f64::consts::FRAC_1_SQRT_2;
        for f in &mut self.bass_xover1 {
            *f = SvfFilter::new(sr_f64);
            f.set_params(150.0, q_bw);
        }
        for f in &mut self.bass_xover_lp2 {
            *f = SvfFilter::new(sr_f64);
            f.set_params(150.0, q_bw);
        }
        for f in &mut self.bass_xover_hp2 {
            *f = SvfFilter::new(sr_f64);
            f.set_params(150.0, q_bw);
        }
        self.bass_env_att_coeff = (-1.0_f64 / (0.004 * sr_f64)).exp();
        self.bass_env_rel_coeff = (-1.0_f64 / (0.090 * sr_f64)).exp();
        self.bass_low_hold_samples = ((0.020 * sr_f64).round() as usize).max(1);
        self.bass_gain_att_coeff = (-1.0_f64 / (0.012 * sr_f64)).exp();
        self.bass_high_yield_att_coeff = (-1.0_f64 / (0.350 * sr_f64)).exp();
        self.bass_high_yield_rel_coeff = (-1.0_f64 / (0.800 * sr_f64)).exp();
        self.fast_release_coeff = (-1.0_f32 / (0.020 * sample_rate)).exp();
        self.slow_release_coeff = (-1.0_f32 / (0.250 * sample_rate)).exp();
        self.rms_coeff = 1.0 - (-1.0_f32 / (0.050 * sample_rate)).exp();
    }

    // ── Internal helpers ──────────────────────────────────────────────────

    /// Resize the lookahead state to the current configuration.
    ///
    /// Reachable from `set_lookahead_ms`, `set_sample_rate` and
    /// `set_true_peak_mode` — all settable values, and all of them callable
    /// while a stream is running. The shrink case is the dangerous one, and it
    /// is the common one: a host lowering the lookahead, or switching the
    /// detector off to save the detector's 50 samples of delay, must not
    /// allocate. Both `resize` and `reserve` already avoid allocating when the
    /// target is at or below the current capacity, so the only thing needed was
    /// to not ask for more than the configuration actually requires — which
    /// the old `reserve(lookahead_samples + 2)` did on every call.
    ///
    /// Growing past the current capacity does allocate, and that has to happen
    /// on a control thread: it is a one-time cost for a new, larger
    /// configuration, and pretending otherwise would mean either a refusal to
    /// grow or a smaller limit than the settings describe. `dsp::limiter` is
    /// documented as a control-path-only configuration surface for this reason.
    fn rebuild_buffers(&mut self) {
        self.lookahead_samples = ((self.lookahead_secs * self.sample_rate).round() as usize).max(1);
        // The audio delay line must hold the lookahead window plus the FIR
        // detector's own group delay when Fir4x mode is active.
        let buf_len = (self.audio_delay_samples() + 1).next_power_of_two();
        // Only a *length* change invalidates the ring's contents. When the new
        // configuration still fits the same power-of-two buffer (5 ms → 6 ms at
        // 48 kHz, say) the delay line is left untouched: the audio stays
        // continuous instead of restarting with a silent fill. A real resize
        // does have to restart (the read offset is a ring index), which is a
        // deliberate, user-initiated discontinuity.
        let len_changed = self.delay_lines[0].len() != buf_len;
        for line in &mut self.delay_lines {
            // `resize` down is free; `resize` up is the documented one-time
            // allocation for a new, larger configuration.
            line.resize(buf_len, 0.0);
            if len_changed {
                line.fill(0.0);
            }
        }
        if len_changed {
            self.delay_write_pos = 0;
        } else {
            self.delay_write_pos &= buf_len - 1;
        }
        let peak_len = self.lookahead_samples + 2;
        // `reserve` allocates only when the request exceeds the current
        // capacity, so guarding on that makes the steady case free. The deque's
        // own push path already refuses to exceed its capacity, so a deque that
        // is short on room degrades to a reset rather than to an allocation.
        if self.monotonic_deque.capacity() < peak_len {
            self.monotonic_deque.reserve(peak_len);
        }
        for deque in &mut self.link_deques {
            if deque.capacity() < peak_len {
                deque.reserve(peak_len);
            }
        }
        // In-place lookahead change (same buffer length): the deque entries are
        // absolute sample indices and the window scan pops everything outside
        // the new window, so they remain valid. Keeping them means the gain
        // envelope continues from where it was instead of snapping back to
        // unity on a lookahead edit.
        if !len_changed {
            return;
        }
        self.monotonic_deque.clear();
        for deque in &mut self.link_deques {
            deque.clear();
        }
        self.sample_counter = 0;
        self.current_gain = 1.0;
        self.channel_gains = [1.0; crate::buffer::MAX_CHANNELS];
        for meter in &mut self.fir_meters {
            meter.reset();
        }
    }

    /// Group delay of the active detector in input samples: the FIR's own
    /// group delay in Fir4x mode, zero for the sample-peak detector.
    pub fn detector_delay_samples(&self) -> usize {
        match self.true_peak_mode {
            TruePeakMode::SamplePeak => 0,
            TruePeakMode::Fir4x => crate::dsp::true_peak::detector_delay_samples(),
        }
    }

    /// Detector-only group delay in milliseconds (0 for the sample-peak
    /// detector; the FIR's group delay when the true-peak detector is active).
    pub fn detector_delay_ms(&self) -> f32 {
        self.detector_delay_samples() as f32 / self.sample_rate.max(1.0) * 1000.0
    }

    /// Length of the audio delay line in samples. The gain is computed from
    /// a `lookahead_samples`-wide window, but the audio must additionally be
    /// delayed by the detector's group delay so the predictive gain still
    /// runs *ahead* of the transient that produced it.
    fn audio_delay_samples(&self) -> usize {
        self.lookahead_samples + self.detector_delay_samples()
    }

    /// Smooth exponential ceiling knee at `[0.965c .. c]`.
    ///
    /// Leaves signals below `0.965c` bit-identical (no high-frequency
    /// rolloff, no distortion) and curves the last 3.5 % smoothly into the
    /// ceiling. Every mode uses it as the final sample-domain guard, because
    /// a hard `clamp` is a distortion generator: the previous Transparent
    /// path clamped, and on a bass-boosted programme that measured −45 dB of
    /// harmonics where the same signal through this knee measures below the
    /// noise floor of the measurement.
    #[inline]
    fn ceiling_knee_sample(x: f64, c: f64) -> f64 {
        let thresh = c * 0.965;
        let ax = x.abs();
        if ax <= thresh {
            return x;
        }
        let range = (c - thresh).max(1e-9);
        let over = ax - thresh;
        (x.signum() * (thresh + range * (1.0 - (-over / range).exp()))).clamp(-c, c)
    }

    /// Split-band dynamic bass protection (`LimiterMode::BassSafe`).
    ///
    /// The split is an LR4 crossover at 150 Hz. Its two branches re-sum to a
    /// flat magnitude response, so with no gain reduction this stage is
    /// transparent in level and contributes only the LR4 allpass phase.
    ///
    /// # What the two bands do
    ///
    /// * **High band (`> 150 Hz`) is not level-shaped.** Not ducked, not
    ///   compressed, not saturated. A bass boost must not move the vocals;
    ///   LR4 recombination still applies its allpass phase. The only way to
    ///   keep vocal *level* unchanged is to not alter the high band.
    /// * **Low band (`<= 150 Hz`) is limited by its envelope**, against a
    ///   budget of `0.93 · clamp(ceiling - high_env, 0.85c, c)`. The reserved
    ///   7 % keeps normal corrections out of the last-resort output knee,
    ///   which otherwise would add harmonics. The gain is a smooth function
    ///   of a 4 ms peak envelope, so it is piecewise constant across a bass
    ///   cycle and adds no harmonics: the bass gets quieter, never distorted.
    ///
    /// The budget is the ceiling minus the level the high band is using —
    /// whatever the mids need is not available to the bass, and whatever the
    /// bass does not use is available to it again. That is a *dynamic
    /// allocation of the same ceiling*, not a global duck. The 85 % floor is
    /// what keeps the control monotone: a pure `ceiling - high_env` budget
    /// shrinks as the mids get louder, so a preamp increase would take bass
    /// away. With the floor the preamp raises the mids and leaves the bass
    /// where it was, and a quieter mix lets the bass use more of the ceiling
    /// than a dense one does.
    ///
    /// The floor is deliberately higher than the original 0.80c × 0.90: on a
    /// hot master the bass envelope after a heavy shelf boost is several
    /// times the ceiling, and a low floor threw almost all of that boost
    /// away — a +12 dB shelf arrived as roughly +4 dB of actual bass.
    /// Letting the low band use up to ~79 % of the ceiling before the clean
    /// reserve keeps the reserve's purpose (ordinary corrections stay out of
    /// the output knee) while delivering audibly more bass; the broadband
    /// lookahead stage and the ceiling knee still bound the summed peaks.
    ///
    /// # Why the shape is a rational knee and not `tanh`
    ///
    /// A saturating waveshaper applied to the low band was the previous
    /// design. It is the wrong tool: it distorts on purpose, emits harmonics
    /// that land squarely in the 150-400 Hz "mud" region the ear reads as
    /// boxiness, and measures 5 % THD at 45 Hz. Below, `d / (1 + d)` shapes
    /// the *envelope*, so the same soft knee exists with no waveform content
    /// of its own. The knee starts at 75 % of the budget, which keeps roughly
    /// the first 2.5 dB of bass boost entirely free and makes the knee's
    /// approach to the budget asymptote steeper, so more of a heavy boost
    /// survives.
    #[inline]
    fn apply_bass_safe_stereo(&mut self, left: &mut f64, right: &mut f64) {
        let (sub1_l, _, dry1_l, _) = self.bass_xover1[0].process_multimode(*left);
        let (low_l, _, _, _) = self.bass_xover_lp2[0].process_multimode(sub1_l);
        let (_, _, high_l, _) = self.bass_xover_hp2[0].process_multimode(dry1_l);

        let (sub1_r, _, dry1_r, _) = self.bass_xover1[1].process_multimode(*right);
        let (low_r, _, _, _) = self.bass_xover_lp2[1].process_multimode(sub1_r);
        let (_, _, high_r, _) = self.bass_xover_hp2[1].process_multimode(dry1_r);

        self.update_bass_safe_gains(low_l.abs().max(low_r.abs()), high_l.abs().max(high_r.abs()));
        *left = low_l * self.bass_low_gain + high_l * self.bass_high_yield_gain;
        *right = low_r * self.bass_low_gain + high_r * self.bass_high_yield_gain;
    }

    #[inline]
    fn apply_bass_safe_split(&mut self, samples: &mut [f64], ch: usize) {
        let mut low = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut high = [0.0f64; crate::buffer::MAX_CHANNELS];
        let mut low_peak = 0.0f64;
        let mut high_peak = 0.0f64;

        for i in 0..ch {
            let (sub1, _, dry1, _) = self.bass_xover1[i].process_multimode(samples[i]);
            let (l, _, _, _) = self.bass_xover_lp2[i].process_multimode(sub1);
            let (_, _, h, _) = self.bass_xover_hp2[i].process_multimode(dry1);
            low[i] = l;
            high[i] = h;
            low_peak = low_peak.max(l.abs());
            high_peak = high_peak.max(h.abs());
        }

        self.update_bass_safe_gains(low_peak, high_peak);

        for i in 0..ch {
            samples[i] = low[i] * self.bass_low_gain + high[i] * self.bass_high_yield_gain;
        }
    }

    #[inline]
    fn update_bass_safe_gains(&mut self, low_peak: f64, high_peak: f64) {
        let c = self.ceiling_linear as f64;
        if c <= 0.0 {
            return;
        }

        if low_peak >= self.bass_low_env {
            self.bass_low_env = crate::buffer::flush_denormal_f64(
                low_peak + (self.bass_low_env - low_peak) * self.bass_env_att_coeff,
            );
            self.bass_low_hold_left = self.bass_low_hold_samples;
        } else if self.bass_low_hold_left > 0 {
            self.bass_low_hold_left -= 1;
        } else {
            self.bass_low_env = crate::buffer::flush_denormal_f64(
                low_peak + (self.bass_low_env - low_peak) * self.bass_env_rel_coeff,
            );
        }
        self.bass_high_env = Self::follow_envelope(
            self.bass_high_env,
            high_peak,
            self.bass_env_att_coeff,
            self.bass_env_rel_coeff,
        );

        // The mids own whatever they are using; the bass may use the rest,
        // with an 85.5 % floor before the 6.5 % clean-headroom reserve. When the
        // user requests heavy Bass Shelf boost (> +2 dB) on a hot master where
        // dense upper-band energy (> 42 % of ceiling) competes with boosted
        // bass, slowly yield excess upper-band density (350 ms / 800 ms slew,
        // zero beat pumping) to free ceiling room for bass.
        const CLEAN_BUDGET_SCALE: f64 = 0.935;
        let pre_budget = ((c - self.bass_high_env).clamp(c * 0.855, c)) * CLEAN_BUDGET_SCALE;

        let target_high_yield =
            if self.bass_priority_db > 2.0 && self.bass_low_env > pre_budget * 0.94 {
                let need_ratio = (pre_budget * 0.94 / self.bass_low_env).clamp(0.0, 1.0);
                let dense_floor = if self.bass_high_env > c * 0.42 {
                    (c * 0.24 / self.bass_high_env).max(self.bass_dense_min_high_yield_linear)
                } else {
                    1.0
                };
                let min_yield = self.bass_min_high_yield_linear.min(dense_floor);
                need_ratio.clamp(min_yield, 1.0)
            } else {
                1.0
            };
        let y_coeff = if target_high_yield < self.bass_high_yield_gain {
            self.bass_high_yield_att_coeff
        } else {
            self.bass_high_yield_rel_coeff
        };
        self.bass_high_yield_gain = crate::buffer::flush_denormal_f64(
            target_high_yield + (self.bass_high_yield_gain - target_high_yield) * y_coeff,
        )
        .clamp(0.25, 1.0);

        let high_scaled_env = self.bass_high_env * self.bass_high_yield_gain;
        let low_floor = if self.bass_priority_db > 2.0 && self.bass_high_yield_gain < 0.98 {
            // Only expand low_budget as the upper band yields room, keeping
            // low + high_scaled near the clean ceiling knee so THD stays < -50 dB.
            (1.03 - high_scaled_env / c).clamp(0.855, 0.94) * c
        } else {
            c * 0.855
        };
        let low_budget = ((c - high_scaled_env).clamp(low_floor, c)) * CLEAN_BUDGET_SCALE;

        let knee_frac = if self.bass_priority_db > 0.0 {
            0.84
        } else {
            0.78
        };
        let knee = low_budget * knee_frac;
        let span = (low_budget - knee).max(1e-9);
        let desired = if self.bass_low_env > knee {
            let d = (self.bass_low_env - knee) / span;
            let limited = knee + span * (d / (1.0 + d));
            (limited / self.bass_low_env).min(1.0)
        } else {
            1.0
        };

        // One gain-step guard: the target is already the ratio of a smoothed
        // envelope, but a discontinuity in the *input* (a seek, a hard cut)
        // would step it. Slew toward the target with a 12 ms attack so the
        // applied gain stays steady across a bass cycle (a 4 ms slew left
        // measurable AM harmonics on sustained tones); the broadband
        // lookahead stage covers the first cycle of a sudden transient.
        let coeff = if desired < self.bass_low_gain {
            self.bass_gain_att_coeff
        } else {
            self.bass_env_rel_coeff
        };
        self.bass_low_gain = desired + (self.bass_low_gain - desired) * coeff;
        self.bass_low_gain = crate::buffer::flush_denormal_f64(self.bass_low_gain).clamp(0.0, 1.0);
    }

    /// Asymmetric one-pole peak follower: snap up on `attack`, decay on
    /// `release`. Both coefficients are precomputed.
    #[inline]
    fn follow_envelope(env: f64, peak: f64, attack: f64, release: f64) -> f64 {
        let coeff = if peak > env { attack } else { release };
        crate::buffer::flush_denormal_f64(peak + (env - peak) * coeff)
    }

    #[inline]
    fn soft_clip_sample(&self, sample: f32) -> f32 {
        let abs_sample = sample.abs();
        let limit = self.ceiling_linear;
        let threshold = limit * 0.8;
        if abs_sample <= threshold {
            return sample;
        }
        let over = abs_sample - threshold;
        let range = limit - threshold;
        let saturated = threshold + range * (1.0 - (-over / range).exp());
        sample.signum() * saturated
    }

    /// First antiderivative F1(x) = ∫ f(u) du of the soft-clipping function f(x).
    ///
    /// Used for 1st-order Antiderivative Anti-Aliasing (ADAA) to suppress inharmonic aliasing hash.
    #[inline]
    fn soft_clip_antiderivative(&self, x: f32) -> f64 {
        let ax = x.abs() as f64;
        let limit = self.ceiling_linear as f64;
        let threshold = limit * 0.8;
        if ax <= threshold {
            return 0.5 * ax * ax;
        }
        let over = ax - threshold;
        let range = limit - threshold;
        (threshold + range) * over
            + 0.5 * threshold * threshold
            + range * range * ((-over / range).exp() - 1.0)
    }

    /// 1st-order ADAA soft-clip sample per channel.
    #[inline]
    fn soft_clip_sample_adaa(&mut self, ch: usize, sample: f64) -> f64 {
        let x_prev = self.saturate_prev_x[ch];
        let delta = sample - x_prev;
        let out = if delta.abs() < 1e-5 {
            self.soft_clip_sample(((sample + x_prev) * 0.5) as f32) as f64
        } else {
            (self.soft_clip_antiderivative(sample as f32)
                - self.soft_clip_antiderivative(x_prev as f32))
                / delta
        };
        self.saturate_prev_x[ch] = sample;
        out
    }

    /// Push an ALREADY-COMPUTED `peak` for channel `ch` into its own
    /// sliding-window detector and return it.
    ///
    /// Structurally identical to the linked detector above, but per channel —
    /// which is the whole difference between a linked and an unlinked limiter.
    /// Only called while `stereo_link < 1.0`, so the linked path is untouched.
    ///
    /// Takes the peak as an argument rather than deriving it from the sample:
    /// deriving it here meant calling `fir_meters[ch].process_sample` a second
    /// time for a sample the linked path had already fed to the polyphase
    /// buffer, which both doubled-counted the sample and halved the effective
    /// detector group delay.
    fn push_link_deque(&mut self, ch: usize, peak: f32, cur_idx: usize) -> f32 {
        let deque = &mut self.link_deques[ch];
        while let Some(&(_, val)) = deque.back() {
            if val <= peak {
                deque.pop_back();
            } else {
                break;
            }
        }
        if deque.len() < deque.capacity() {
            deque.push_back((cur_idx, peak));
        } else {
            // Same invariant, same reasoning as the linked deque: a capacity
            // shortfall is a construction bug, so count it rather than panic on
            // the audio thread.
            self.deque_resets = self.deque_resets.saturating_add(1);
            deque.clear();
            deque.push_back((cur_idx, peak));
        }

        let window_start = cur_idx.saturating_sub(self.lookahead_samples);
        while let Some(&(idx, _)) = deque.front() {
            if idx < window_start {
                deque.pop_front();
            } else {
                break;
            }
        }
        peak
    }
}

#[cfg(test)]
mod tests {
    /// Measure the reconstructed true peak of a block of samples.
    ///
    /// Uses the same 4× detector the limiter's own `Fir4x` mode uses, so a
    /// limiter test that only compared samples would be testing the thing
    /// that is already broken. The whole point of the fs/4 case below is that
    /// the *samples* are fine and the waveform is not.
    fn true_peak_of(samples: &[f32]) -> f64 {
        let mut meter = crate::dsp::true_peak::TruePeakMeter::new();
        for &s in samples {
            meter.process_sample(s as f64);
        }
        meter.max_true_peak_linear()
    }

    /// An fs/4 45° sine at 0 dBFS: sample peaks 0.707, reconstructed peak 1.0.
    fn intersample_probe(len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                (2.0 * std::f64::consts::PI * 0.25 * i as f64 + std::f64::consts::FRAC_PI_4).sin()
                    as f32
            })
            .collect()
    }

    #[test]
    fn the_default_detector_is_true_peak_not_sample_peak() {
        // A default of `SamplePeak` here would be the bug this whole change
        // exists to fix, so it is asserted rather than assumed: with a
        // sample-peak detector, a limiter can be at unity gain and still let
        // +3 dBTP through, and every downstream test would still pass because
        // the samples were in range.
        assert_eq!(TruePeakMode::default(), TruePeakMode::Fir4x);
        assert_eq!(
            LookaheadLimiter::new(48_000.0).true_peak_mode,
            TruePeakMode::Fir4x
        );
    }

    #[test]
    fn an_intersample_sine_stays_under_the_declared_ceiling() {
        let rate = 48_000.0f32;
        let ceiling_db = -0.3f64;
        let ceiling = 10f64.powf(ceiling_db / 20.0);
        let probe = intersample_probe(8_192);
        let mut limiter = LookaheadLimiter::new(rate);

        // Prime the delay line and the FIR detector with silence, then feed the
        // probe.
        let mut out = Vec::with_capacity(probe.len());
        for _ in 0..512 {
            limiter.process(0.0, 0.0);
        }
        for &s in &probe {
            let (l, r) = limiter.process(s, s);
            out.push(l.max(r));
        }
        // Drain the lookahead so the tail is not excluded from the measurement.
        for _ in 0..512 {
            let (l, r) = limiter.process(0.0, 0.0);
            out.push(l.max(r));
        }

        let observed_sample_peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
        let observed_true_peak = true_peak_of(&out);
        assert!(
            observed_true_peak <= ceiling + 1e-3,
            "true peak {observed_true_peak:.6} ({:.2} dBTP) exceeded the \
             declared ceiling {ceiling_db} dBFS",
            20.0 * observed_true_peak.log10()
        );
        // The distinction that makes this test worth having: a sample-peak
        // measurement of this signal would look comfortably in-range, and a
        // true-peak measurement would not.
        assert!(
            observed_sample_peak < observed_true_peak,
            "this probe must be one where samples under-report: samples {observed_sample_peak:.6}, \
             true peak {observed_true_peak:.6}"
        );
    }

    #[test]
    fn a_sample_peak_limiter_is_the_thing_this_change_fixes() {
        // The control: the same probe through the same limiter with the
        // detector disarmed. It passes a sample-peak check and fails a
        // true-peak one, which is the entire argument for arming Fir4x by
        // default. If this test ever starts failing, the probe has stopped
        // being an inter-sample probe and the test above is proving nothing.
        let rate = 48_000.0f32;
        let ceiling_db = -0.3f64;
        let ceiling = 10f64.powf(ceiling_db / 20.0);
        let mut limiter = LookaheadLimiter::new(rate);
        limiter.enable_true_peak(false);

        let mut out = Vec::new();
        for _ in 0..512 {
            limiter.process(0.0, 0.0);
        }
        for &s in &intersample_probe(8_192) {
            let (l, r) = limiter.process(s, s);
            out.push(l.max(r));
        }
        for _ in 0..512 {
            let (l, r) = limiter.process(0.0, 0.0);
            out.push(l.max(r));
        }

        let observed_true_peak = true_peak_of(&out);
        assert!(
            observed_true_peak > ceiling,
            "with the detector disarmed the signal should overshoot the ceiling; \
             it measured {observed_true_peak:.6} against {ceiling:.6}, so the \
             armed test above is not testing what it claims to"
        );
    }

    #[test]
    fn the_latency_published_for_the_policy_matches_the_detector() {
        let mut limiter = LookaheadLimiter::new(48_000.0);
        let armed = limiter.latency_ms();
        limiter.enable_true_peak(false);
        let disarmed = limiter.latency_ms();
        assert!(
            (armed - disarmed - 50.0 / 48.0).abs() < 1e-3,
            "the detector's 50-sample group delay: armed {armed} ms, disarmed {disarmed} ms"
        );
        assert!(
            (disarmed - 5.0).abs() < 1e-3,
            "5 ms of lookahead by default"
        );
    }

    #[test]
    fn stereo_link_actually_links() {
        // `set_stereo_link` used to store a field nothing read, so every
        // setting behaved identically. Linked, a loud right channel pulls the
        // left down with it; unlinked, it does not.
        const RATE: f32 = 48_000.0;

        fn run(link: f32) -> f64 {
            let mut limiter = LookaheadLimiter::new(RATE);
            limiter.set_stereo_link(link);
            for _ in 0..512 {
                limiter.process(0.0, 0.0);
            }
            // A very loud right, a quiet left. With a link, the left is pulled
            // down to protect the right; without one, it passes untouched.
            for _ in 0..2048 {
                limiter.process(0.05, 2.0);
            }
            let mut tail = Vec::with_capacity(2048);
            for _ in 0..2048 {
                let (l, r) = limiter.process(0.05, 2.0);
                tail.push(l);
                assert!(r <= 1.0);
            }
            tail.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64
        }

        let linked = run(1.0);
        let unlinked = run(0.0);
        assert!(
            linked < unlinked * 0.5,
            "a linked limiter must pull the quiet channel down with the loud one: \
             linked left peak {linked:.4}, unlinked {unlinked:.4}"
        );
    }

    #[test]
    fn a_linked_limiter_is_bit_identical_with_the_unlinked_path_bypassed() {
        // The default is `link == 1.0`, and at 1.0 the unlinked detectors
        // must contribute *exactly* nothing. Arming true-peak and adding
        // stereo-link support must not have changed the output of a single
        // existing render, and the only way to know that is to compare bits.
        fn run(link: f32) -> Vec<(f32, f32)> {
            let mut limiter = LookaheadLimiter::new(48_000.0);
            limiter.set_stereo_link(link);
            let mut out = Vec::new();
            for i in 0..2_048 {
                let t = i as f32 * 0.01;
                out.push(limiter.process(0.4 * t.sin(), 0.7 * t.cos()));
            }
            out
        }
        assert_eq!(
            run(1.0),
            run(0.999),
            "link 1.0 must bypass the unlinked path"
        );
    }
    use super::*;

    #[test]
    fn test_limiter_prevents_clipping() {
        let mut limiter = LookaheadLimiter::new(44100.0);
        for _ in 0..1000 {
            let (l, r) = limiter.process(1.5, 1.5);
            assert!(l.abs() <= 1.5);
            assert!(r.abs() <= 1.5);
        }
    }

    #[test]
    fn test_limiter_passes_quiet_signal() {
        let mut limiter = LookaheadLimiter::new(44100.0);
        for _ in 0..1000 {
            let _ = limiter.process(0.1, 0.1);
        }
        let (l, r) = limiter.process(0.1, 0.1);
        assert!(
            (l - 0.1).abs() < 0.05,
            "Quiet signal should pass through: l={}",
            l
        );
        assert!(
            (r - 0.1).abs() < 0.05,
            "Quiet signal should pass through: r={}",
            r
        );
    }

    #[test]
    fn test_limiter_disabled_passthrough() {
        let mut limiter = LookaheadLimiter::new(44100.0);
        limiter.set_enabled(false);
        let (l, r) = limiter.process(0.5, 0.5);
        assert!((l - 0.5).abs() < 1e-5);
        assert!((r - 0.5).abs() < 1e-5);
    }

    #[test]
    fn test_limiter_flush_returns_delayed_tail() {
        let sr = 48000.0f32;
        let lookahead_ms = 5.0f32;
        let lookahead_samples = ((sr * lookahead_ms / 1000.0).ceil() as usize).max(1);

        let mut limiter = LookaheadLimiter::new_with_mode(
            sr,
            lookahead_ms,
            0.5,
            100.0,
            -0.3,
            LimiterMode::Transparent,
        );
        limiter.set_true_peak_mode(TruePeakMode::SamplePeak);

        // Warm up with silence so the impulse lands well inside the window.
        for _ in 0..lookahead_samples {
            limiter.process(0.0, 0.0);
        }
        // A single quiet impulse that is under the ceiling.
        limiter.process(0.5, 0.5);

        let tail = limiter.flush();
        assert_eq!(
            tail.len(),
            lookahead_samples,
            "flush must emit the whole delay-line tail"
        );
        // The impulse is the last real sample fed, so it must be the last
        // sample flushed (everything after it is silence).
        let last = tail[tail.len() - 1];
        assert!(
            (last.0 - 0.5).abs() < 1e-3,
            "impulse should emerge at the end of the flushed tail, got {}",
            last.0
        );
        assert!((last.1 - 0.5).abs() < 1e-3);
    }

    #[test]
    fn test_monotonic_deque_stays_within_preallocated_capacity() {
        let mut limiter = LookaheadLimiter::new(48_000.0);
        let capacity = limiter.monotonic_deque.capacity();
        for i in 0..100_000 {
            let sample = ((i * 17) % 1000) as f32 / 1000.0;
            limiter.process(sample, -sample);
            assert!(limiter.monotonic_deque.len() <= capacity);
        }
        assert_eq!(limiter.monotonic_deque.capacity(), capacity);
    }

    #[test]
    fn test_limiter_reset() {
        let mut limiter = LookaheadLimiter::new(44100.0);
        limiter.set_ceiling_db(-1.0);
        for _ in 0..100 {
            limiter.process(1.0, 1.0);
        }
        limiter.reset();
        assert!((limiter.current_gain() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_transparent_mode_no_soft_clip() {
        // In Transparent mode, output should be hard-clamped at ceiling, not soft-clipped.
        // Soft-clip gives a value slightly BELOW ceiling for very loud inputs;
        // hard-clamp gives exactly ceiling.
        let ceiling_db = -3.0;
        let ceiling_lin = 10.0_f32.powf(ceiling_db / 20.0); // ≈ 0.707
        let mut limiter = LookaheadLimiter::new_with_mode(
            44100.0,
            5.0,
            0.5,
            100.0,
            ceiling_db,
            LimiterMode::Transparent,
        );
        let mut max_out = 0.0_f32;
        for _ in 0..5000 {
            let (l, _) = limiter.process(2.0, 2.0);
            max_out = max_out.max(l.abs());
        }
        assert!(
            max_out <= ceiling_lin + 1e-4,
            "Output exceeded ceiling: {}",
            max_out
        );
        // The output lands *below* the ceiling, and it used to be asserted to
        // land exactly on it. That assertion encoded sample-peak behaviour: a
        // hard clamp engages only once a sample exceeds the ceiling, so with a
        // sample-peak detector 2.0 in is 0.707 out. The armed detector reduces
        // gain from the *reconstructed* peak, which for a step overshoots the
        // step value, so the gain reduction is slightly deeper and the samples
        // finish slightly lower. That is the whole point: the ceiling applies
        // to the waveform, so the samples must leave room for it.
        //
        // The pair of assertions is the test. Disarming the detector has to
        // bring the hard clamp back, or the first one is not measuring the
        // detector at all.
        assert!(
            max_out < ceiling_lin * 0.99,
            "with the true-peak detector armed the samples must sit below the \
             ceiling, leaving room for the inter-sample peak; got {max_out} \
             against a ceiling of {ceiling_lin}"
        );

        let mut disarmed = LookaheadLimiter::new_with_mode(
            44100.0,
            5.0,
            0.5,
            100.0,
            ceiling_db,
            LimiterMode::Transparent,
        );
        disarmed.enable_true_peak(false);
        let mut max_disarmed = 0.0_f32;
        for _ in 0..5000 {
            let (l, _) = disarmed.process(2.0, 2.0);
            max_disarmed = max_disarmed.max(l.abs());
        }
        assert!(
            max_disarmed > ceiling_lin * 0.99,
            "with the sample-peak detector the hard clamp must engage and reach \
             the ceiling exactly — that is what Transparent means; got {max_disarmed}"
        );
    }

    #[test]
    fn test_saturate_mode_applies_soft_clip() {
        let ceiling_db = -3.0;
        let ceiling_lin = 10.0_f32.powf(ceiling_db / 20.0);
        let mut limiter = LookaheadLimiter::new_with_mode(
            44100.0,
            5.0,
            0.5,
            100.0,
            ceiling_db,
            LimiterMode::Saturate,
        );
        let mut last_out = 0.0_f32;
        for _ in 0..5000 {
            let (l, _) = limiter.process(2.0, 2.0);
            last_out = l.abs();
        }
        // Soft-clip asymptote is strictly less than ceiling for extreme input
        assert!(
            last_out <= ceiling_lin + 1e-4,
            "Saturate should not exceed ceiling: {}",
            last_out
        );
    }

    #[test]
    fn test_soft_clip_compat_api() {
        let mut a = LookaheadLimiter::new(44100.0);
        a.set_soft_clip(true);
        assert_eq!(a.mode, LimiterMode::Saturate);
        a.set_soft_clip(false);
        assert_eq!(a.mode, LimiterMode::Transparent);
    }

    #[test]
    fn test_true_peak_fir_mode_triggers_earlier() {
        // A near-Nyquist sine with amplitude 0.95 has sample peaks ≤ 0.95,
        // but can have true-peaks exceeding 0.966 (-0.3 dB) due to inter-sample
        // reconstruction.  The FIR true-peak detector should trigger gain
        // reduction where the sample-peak detector would not.
        let sr = 44100.0_f32;
        let freq = 0.45 * (sr / 2.0);
        let amplitude = 0.95;
        let ceiling_db = -0.3; // ≈ 0.966 linear

        let mut sp_limiter = LookaheadLimiter::new(sr);
        sp_limiter.set_ceiling_db(ceiling_db);
        sp_limiter.set_true_peak_mode(TruePeakMode::SamplePeak);

        let mut tp_limiter = LookaheadLimiter::new(sr);
        tp_limiter.set_ceiling_db(ceiling_db);
        tp_limiter.set_true_peak_mode(TruePeakMode::Fir4x);

        let mut sp_min_gain = 1.0_f32;
        let mut tp_min_gain = 1.0_f32;
        for i in 0..10000 {
            let t = i as f32 / sr;
            let s = amplitude * (2.0 * std::f32::consts::PI * freq * t).sin();
            sp_limiter.process(s, s);
            tp_limiter.process(s, s);
            sp_min_gain = sp_min_gain.min(sp_limiter.current_gain());
            tp_min_gain = tp_min_gain.min(tp_limiter.current_gain());
        }
        // The FIR true-peak detector should have more gain reduction
        // (lower min gain) than the sample-peak detector.
        assert!(
            tp_min_gain <= sp_min_gain,
            "FIR true-peak should trigger more gain reduction: tp={} sp={}",
            tp_min_gain,
            sp_min_gain
        );
    }

    #[test]
    fn test_predictive_envelope_no_overshoot() {
        // With the predictive envelope, feeding a single-sample impulse
        // followed by silence should not produce output that exceeds the ceiling.
        let mut limiter = LookaheadLimiter::new(44100.0);
        limiter.set_ceiling_db(-0.3);
        let ceiling = 10.0_f32.powf(-0.3 / 20.0);

        // Warm up
        for _ in 0..500 {
            limiter.process(0.0, 0.0);
        }
        // Single impulse
        limiter.process(2.0, 2.0);
        // Drain lookahead — check that output never exceeds ceiling
        let mut max_out = 0.0_f32;
        for _ in 0..500 {
            let (l, _) = limiter.process(0.0, 0.0);
            max_out = max_out.max(l.abs());
        }
        assert!(
            max_out <= ceiling + 1e-4,
            "Predictive envelope: output exceeded ceiling after impulse; got {}",
            max_out
        );
    }

    #[test]
    fn test_mastering_mode_program_dependent_release() {
        let sr = 48000.0f32;
        let mut limiter = LookaheadLimiter::new(sr);
        limiter.set_mode(LimiterMode::Mastering);
        limiter.set_ceiling_db(-0.3);

        // Feed impulse
        limiter.process(3.0, 3.0);
        let mut min_gain = 1.0f32;
        for _ in 0..300 {
            limiter.process(0.0, 0.0);
            min_gain = min_gain.min(limiter.current_gain());
        }
        assert!(
            min_gain < 0.5,
            "Gain must reduce significantly for 3.0 impulse (got {min_gain})"
        );

        // Allow release recovery over 40,000 samples (~3 time constants)
        for _ in 0..40_000 {
            limiter.process(0.0, 0.0);
        }
        let recovered_gain = limiter.current_gain();
        assert!(
            recovered_gain > 0.95,
            "Mastering limiter must recover gain back to unity (got {recovered_gain})"
        );
    }

    #[test]
    fn test_safety_mode_zero_overshoot() {
        let sr = 48000.0f32;
        let mut limiter = LookaheadLimiter::new(sr);
        limiter.set_mode(LimiterMode::Safety);
        limiter.set_ceiling_db(-0.5);
        let ceiling = 10.0_f32.powf(-0.5 / 20.0);

        // Feed massive overload steps
        for _ in 0..1000 {
            let (l, r) = limiter.process(10.0, -10.0);
            assert!(
                l.abs() <= ceiling + 1e-4,
                "Safety mode output must never exceed ceiling"
            );
            assert!(
                r.abs() <= ceiling + 1e-4,
                "Safety mode output must never exceed ceiling"
            );
        }
    }

    #[test]
    fn test_clipper_limiter_and_stereo_link() {
        let sr = 48000.0f32;
        let mut limiter = LookaheadLimiter::new(sr);
        limiter.set_mode(LimiterMode::ClipperLimiter);
        limiter.set_stereo_link(0.5);
        assert_eq!(limiter.stereo_link(), 0.5);

        for _ in 0..1000 {
            let (l, r) = limiter.process(2.0, 2.0);
            assert!(l <= 1.0 && r <= 1.0);
        }
    }

    /// Reconfiguring the limiter downward must not allocate.
    ///
    /// `set_lookahead_ms`, `set_sample_rate` and `set_true_peak_mode` all
    /// reach `rebuild_buffers`, and all three are callable while a stream is
    /// running. The shrink case is the one that matters: a host dropping its
    /// lookahead, or switching the true-peak detector off to reclaim the 50
    /// samples it costs, is making the buffers *smaller*, and there is no
    /// reason for that to touch the allocator. The one-time cost of the very
    /// first reconfiguration after construction is deliberately not excluded
    /// by construction alone: a host that reconfigures once at startup is a
    /// control path and can pay it.
    ///
    /// # Why the counter is thread-local
    ///
    /// This test lives in the lib binary alongside ~1,100 others that libtest
    /// runs concurrently. A *process*-global counter also counts every
    /// allocation made by those unrelated tests inside this test's measurement
    /// window, which made this test fail intermittently with small spurious
    /// counts (e.g. "allocated 47 times") that vanished under
    /// `--test-threads=1` — a false negative, not a real regression.
    /// `tests/realtime_alloc_budget.rs` hit the same hazard and
    /// documents it further: libtest's own `get_timed_out_tests` busy-loop
    /// floods the allocator once any sibling test exceeds the 60 s default
    /// timeout.
    ///
    /// A thread-local counter restricts the assertion to allocations made by
    /// the thread that actually runs the limiter — which is precisely the
    /// property under test, and makes the result independent of scheduling.
    #[test]
    fn reconfiguring_the_limiter_downward_does_not_allocate() {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            /// Heap allocations performed on THIS thread while the measurement
            /// window is armed.
            static THREAD_ALLOCS: Cell<usize> = const { Cell::new(0) };
        }

        struct Counting;
        // SAFETY: forwards every call to `System` and only observes the count.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, l: Layout) -> *mut u8 {
                THREAD_ALLOCS.with(|c| c.set(c.get() + 1));
                System.alloc(l)
            }
            unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
                System.dealloc(p, l)
            }
            unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
                THREAD_ALLOCS.with(|c| c.set(c.get() + 1));
                System.realloc(p, l, n)
            }
        }
        #[global_allocator]
        static GLOBAL: Counting = Counting;

        // Start generous, then shrink: a `Vec::resize` down and a `reserve`
        // below the current capacity are both free, so this must not allocate.
        let mut limiter =
            LookaheadLimiter::new_with_params(48_000.0, 20.0, 0.5, 100.0, -0.3, false);
        for _ in 0..500 {
            let _ = limiter.process(0.3, 0.3);
        }

        // One reconfiguration first. The very first call after construction is
        // allowed a one-time cost — the buffers have not been through
        // `rebuild_buffers` before, and a control path is where that belongs —
        // so the claim under test is the one that matters operationally: that
        // reconfiguring *repeatedly* while a stream runs is free. Measured: the
        // first call allocates once, every call after it allocates nothing.
        limiter.set_lookahead(1.0);

        let baseline = THREAD_ALLOCS.with(Cell::get);
        for _ in 0..100 {
            limiter.set_lookahead(1.0);
            let _ = limiter.process(0.3, 0.3);
        }
        let now = THREAD_ALLOCS.with(Cell::get);
        assert_eq!(
            now,
            baseline,
            "shrinking the lookahead allocated {} times",
            now - baseline
        );

        // Disarming the detector also shrinks the audio delay line, by 50
        // samples, and must likewise be free.
        for _ in 0..100 {
            limiter.enable_true_peak(false);
            let _ = limiter.process(0.3, 0.3);
        }
        let now = THREAD_ALLOCS.with(Cell::get);
        assert_eq!(
            now,
            baseline,
            "disabling the true-peak detector allocated {} times",
            now - baseline
        );

        // And re-arming it must be free too, because the line was sized for
        // the armed case to begin with.
        for _ in 0..100 {
            limiter.enable_true_peak(true);
            let _ = limiter.process(0.3, 0.3);
        }
        let now = THREAD_ALLOCS.with(Cell::get);
        assert_eq!(
            now,
            baseline,
            "re-arming the true-peak detector allocated {} times",
            now - baseline
        );
    }

    #[test]
    fn test_adaa_antialiased_soft_clip() {
        let sr = 48000.0;
        let mut limiter =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.5, 100.0, -1.0, LimiterMode::Saturate);

        // Feed a hot high-frequency signal (10 kHz) to exercise ADAA
        let w = std::f32::consts::TAU * 10000.0 / sr;
        for i in 0..1000 {
            let x = 1.5 * (w * i as f32).sin();
            let (l, r) = limiter.process(x, x);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
        }
    }

    /// The player sends the whole limiter bundle on every slider drag, so a
    /// ceiling/attack/release edit must not touch the delay line. Before the
    /// `set_lookahead` no-op guard, `rebuild_buffers` zeroed it and a steady
    /// stream lost ~6 ms of audio (290 samples at 48 kHz) on every drag.
    #[test]
    fn editing_a_parameter_leaves_a_steady_stream_intact() {
        let sr = 48_000.0f32;
        let mut lim = LookaheadLimiter::new_with_params(sr, 5.0, 0.5, 100.0, -0.3, false);
        lim.set_enabled(true);
        let frames = 256usize;
        let mut out = Vec::new();
        for blk in 0..80 {
            let mut l = vec![0.25f32; frames];
            let mut r = vec![0.25f32; frames];
            if blk == 60 {
                // What `SetLimiterParams` applies, unchanged lookahead.
                lim.set_lookahead(5.0);
                lim.set_attack(0.5);
                lim.set_release(100.0);
                lim.set_ceiling_db(-1.0);
            }
            lim.process_block(&mut l, &mut r);
            if blk >= 55 {
                out.extend_from_slice(&l);
            }
        }
        // DC below the ceiling passes at unity: no sample may dip.
        for (i, v) in out.iter().enumerate() {
            assert!(
                (v - 0.25).abs() < 1e-6,
                "sample {i} was {v}, expected steady 0.25 (delay line flushed)"
            );
        }
    }

    /// ... and a lookahead change that still fits the same power-of-two buffer
    /// must keep the audio continuous too.
    #[test]
    fn a_lookahead_change_within_the_same_buffer_keeps_the_stream() {
        let sr = 48_000.0f32;
        let mut lim = LookaheadLimiter::new_with_params(sr, 5.0, 0.5, 100.0, -0.3, false);
        lim.set_enabled(true);
        let frames = 256usize;
        let mut out = Vec::new();
        for blk in 0..60 {
            let mut l = vec![0.25f32; frames];
            let mut r = vec![0.25f32; frames];
            if blk == 40 {
                lim.set_lookahead(6.0);
            }
            lim.process_block(&mut l, &mut r);
            if blk >= 45 {
                out.extend_from_slice(&l);
            }
        }
        for (i, v) in out.iter().enumerate() {
            assert!(
                (v - 0.25).abs() < 1e-6,
                "sample {i} was {v}, expected steady 0.25 after a 5→6 ms edit"
            );
        }
    }

    #[test]
    fn bass_safe_preserves_vocals_under_heavy_bass_boost() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        // Measure over exactly 1.0 s (`48_000` samples) so integer Hz tones
        // (55, 945, 1000, 1055, 4000 Hz) are DFT-orthogonal with zero spectral leakage.
        let n = 72_000usize;
        let measure_start = 24_000usize;

        let f_bass = 55.0f64;
        let f_vocal = 1000.0f64;
        let f_high = 4000.0f64;

        let make_sample = |i: usize| -> f32 {
            let t = i as f64 / sr_f64;
            let bass = 2.4 * (std::f64::consts::TAU * f_bass * t).sin();
            let vocal = 0.25 * (std::f64::consts::TAU * f_vocal * t).sin();
            let high = 0.08 * (std::f64::consts::TAU * f_high * t).sin();
            (bass + vocal + high) as f32
        };

        let dft_mag = |buf: &[f32], freq: f64| -> f64 {
            let mut re = 0.0f64;
            let mut im = 0.0f64;
            let len = buf.len() - measure_start;
            for (idx, &x) in buf[measure_start..].iter().enumerate() {
                let t = (measure_start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len as f64
        };

        let mut lim_trans =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.3, 100.0, -0.1, LimiterMode::Transparent);
        let mut lim_bass =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.3, 100.0, -0.1, LimiterMode::BassSafe);

        let mut out_trans = Vec::with_capacity(n);
        let mut out_bass = Vec::with_capacity(n);
        let ceiling_lin = 10.0_f32.powf(-0.1 / 20.0);

        for i in 0..n {
            let s = make_sample(i);
            let (lt, _) = lim_trans.process(s, s);
            let (lb, _) = lim_bass.process(s, s);
            assert!(
                lb.abs() <= ceiling_lin + 1e-4,
                "BassSafe must never exceed ceiling {ceiling_lin}, got {lb}"
            );
            out_trans.push(lt);
            out_bass.push(lb);
        }

        let vocal_trans = dft_mag(&out_trans, f_vocal);
        let vocal_bass = dft_mag(&out_bass, f_vocal);
        let suppression_trans_db = 20.0 * (vocal_trans / 0.25).log10();
        let suppression_bass_db = 20.0 * (vocal_bass / 0.25).log10();

        assert!(
            suppression_trans_db < -6.0,
            "expected Transparent broadband limiter to crush vocals under +8.7 dBFS bass boost, got {suppression_trans_db:.2} dB"
        );
        assert!(
            suppression_bass_db > -1.5,
            "BassSafe must keep vocals unsuppressed (> -1.5 dB), got {suppression_bass_db:.2} dB (vs Transparent {suppression_trans_db:.2} dB)"
        );

        // Verify low IMD sidebands on vocals (1000 ± 55 Hz)
        let imd_lower = dft_mag(&out_bass, f_vocal - f_bass);
        let imd_upper = dft_mag(&out_bass, f_vocal + f_bass);
        let imd_ratio_db = 20.0 * ((imd_lower + imd_upper).max(1e-9) / vocal_bass).log10();
        assert!(
            imd_ratio_db < -40.0,
            "vocal IMD sidebands must be negligible (< -40 dB), got {imd_ratio_db:.2} dB"
        );
    }

    #[test]
    fn bass_safe_is_linear_below_threshold() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        let mut lim =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.3, 100.0, -0.1, LimiterMode::BassSafe);
        let n = 48_000usize;
        let start = 24_000usize;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / sr_f64;
            let s = (0.15 * (std::f64::consts::TAU * 55.0 * t).sin()
                + 0.15 * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32;
            let (l, _) = lim.process(s, s);
            out.push(l);
        }
        let mut re55 = 0.0f64;
        let mut im55 = 0.0f64;
        let mut re1k = 0.0f64;
        let mut im1k = 0.0f64;
        for (idx, &x) in out[start..].iter().enumerate() {
            let t = (start + idx) as f64 / sr_f64;
            re55 += x as f64 * (std::f64::consts::TAU * 55.0 * t).cos();
            im55 += x as f64 * (std::f64::consts::TAU * 55.0 * t).sin();
            re1k += x as f64 * (std::f64::consts::TAU * 1000.0 * t).cos();
            im1k += x as f64 * (std::f64::consts::TAU * 1000.0 * t).sin();
        }
        let len = (n - start) as f64;
        let m55 = (re55 * re55 + im55 * im55).sqrt() * 2.0 / len;
        let m1k = (re1k * re1k + im1k * im1k).sqrt() * 2.0 / len;
        assert!((20.0 * (m55 / 0.15).log10()).abs() < 0.1);
        assert!((20.0 * (m1k / 0.15).log10()).abs() < 0.1);
    }

    #[test]
    fn bass_safe_preserves_boost_punch_on_hot_tracks() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        let n = 48_000usize;
        let start = 24_000usize;
        let ceiling_lin = 10.0_f32.powf(-0.1 / 20.0);

        let dft_mag = |buf: &[f32], freq: f64| -> f64 {
            let mut re = 0.0f64;
            let mut im = 0.0f64;
            let len = (buf.len() - start) as f64;
            for (idx, &x) in buf[start..].iter().enumerate() {
                let t = (start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len
        };

        let run_case = |bass_amp: f64, treble_amp: f64| -> Vec<f32> {
            let mut lim =
                LookaheadLimiter::new_with_mode(sr, 5.0, 0.3, 100.0, -0.1, LimiterMode::BassSafe);
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f64 / sr_f64;
                let s = (bass_amp * (std::f64::consts::TAU * 60.0 * t).sin()
                    + 0.25 * (std::f64::consts::TAU * 1000.0 * t).sin()
                    + treble_amp * (std::f64::consts::TAU * 9000.0 * t).sin())
                    as f32;
                let (l, _) = lim.process(s, s);
                assert!(
                    l.abs() <= ceiling_lin + 1e-4,
                    "output exceeded ceiling: {l}"
                );
                out.push(l);
            }
            out
        };

        // Hot unboosted track peaking at ~0.95 (-0.4 dBFS) vs EQ boosted (+6 dB bass, +3 dB treble)
        let bypass = run_case(0.50, 0.15);
        let boosted = run_case(1.00, 0.21);

        let bass_delta_db = 20.0 * (dft_mag(&boosted, 60.0) / dft_mag(&bypass, 60.0)).log10();
        let mid_delta_db = 20.0 * (dft_mag(&boosted, 1000.0) / dft_mag(&bypass, 1000.0)).log10();
        let air_delta_db = 20.0 * (dft_mag(&boosted, 9000.0) / dft_mag(&bypass, 9000.0)).log10();

        assert!(
            bass_delta_db > 2.0,
            "BassSafe must deliver clear bass punch increase on hot tracks (> +2 dB), got {bass_delta_db:.2} dB"
        );
        assert!(
            mid_delta_db > -1.0,
            "BassSafe must not suppress vocals during bass boost (> -1 dB), got {mid_delta_db:.2} dB"
        );
        assert!(
            air_delta_db > 2.0,
            "BassSafe must preserve treble boost without attenuation (> +2 dB), got {air_delta_db:.2} dB"
        );
    }

    #[test]
    fn bass_safe_hot_bass_does_not_use_output_distortion_to_make_room() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        let n = 96_000usize;
        let start = 48_000usize;
        let freq = 50.0f64;
        let input_amp = 0.92 * 10.0f64.powf(12.0 / 20.0);

        let mut limiter =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.5, 100.0, -0.1, LimiterMode::BassSafe);
        let mut output = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / sr_f64;
            let sample = (input_amp * (std::f64::consts::TAU * freq * t).sin()) as f32;
            let (left, _) = limiter.process(sample, sample);
            output.push(left);
        }

        let dft_mag = |harmonic: usize| -> f64 {
            let len = (n - start) as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (idx, &x) in output[start..].iter().enumerate() {
                let t = (start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * harmonic as f64 * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len
        };

        let fundamental = dft_mag(1).max(1e-12);
        let harmonic_power = (2..=8).map(|h| dft_mag(h).powi(2)).sum::<f64>();
        let thd_db = 20.0 * (harmonic_power.sqrt() / fundamental).log10();
        assert!(
            thd_db < -50.0,
            "hot bass must not be cleaned up by waveform shaping; THD is {thd_db:.2} dB"
        );
    }

    /// The bass limiter's whole claim in one measurement: a boosted bass band
    /// has to get *louder* without the mid/high band moving and without the
    /// bass waveform picking up harmonics.
    ///
    /// Each assertion here is a defect that used to reach the listener:
    ///
    /// * THD: the previous implementation shaped the low band with `tanh`,
    ///   which measured ≈ −25 dB at 45 Hz. 5 % third harmonic in the bass is
    ///   exactly the "boxy, muddy" reading of the same material, so the
    ///   threshold is set where a waveshaper cannot sneak back in (−50 dB).
    /// * Mid suppression: broadband limiting ducks the vocal on every bass
    ///   hit. The bar here is much tighter than that (−0.5 dB).
    /// * Monotone preamp: with a `c - high_env` budget a +6 dB preamp *lowered*
    ///   the bass, because the louder mids ate its room. Turning the preamp up
    ///   must never take bass away.
    #[test]
    fn bass_boost_arrives_clean_and_never_ducks_the_mids() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        let n = 96_000usize;
        let start = 48_000usize;
        let ceiling = 10.0f32.powf(-0.1 / 20.0) as f64;

        let dft_mag = |buf: &[f32], freq: f64| -> f64 {
            let len = (buf.len() - start) as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (idx, &x) in buf[start..].iter().enumerate() {
                let t = (start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len
        };

        // `gain` is the preamp applied on top of the boosted curve, so the
        // third case is "bass +12, treble +6, preamp +6".
        let run = |bass: f64, treble: f64, gain: f64| -> Vec<f32> {
            let mut lim =
                LookaheadLimiter::new_with_mode(sr, 5.0, 0.5, 100.0, -0.1, LimiterMode::BassSafe);
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f64 / sr_f64;
                let s = gain
                    * (bass * (std::f64::consts::TAU * 55.0 * t).sin()
                        + 0.15 * (std::f64::consts::TAU * 1280.0 * t).sin()
                        + treble * (std::f64::consts::TAU * 6000.0 * t).sin());
                let (l, _) = lim.process(s as f32, s as f32);
                assert!(
                    (l as f64).abs() <= ceiling + 1e-3,
                    "output exceeded the ceiling: {l}"
                );
                out.push(l);
            }
            out
        };

        // Unboosted reference, then the same material through the tone stage
        // (+12 dB at 55 Hz, +6 dB at 6 kHz).
        let flat = run(0.22, 0.04, 1.0);
        let boosted = run(0.22 * 3.98, 0.04 * 2.0, 1.0);

        let bass_delta = 20.0 * (dft_mag(&boosted, 55.0) / dft_mag(&flat, 55.0)).log10();
        let mid_delta = 20.0 * (dft_mag(&boosted, 1280.0) / dft_mag(&flat, 1280.0)).log10();
        let high_delta = 20.0 * (dft_mag(&boosted, 6000.0) / dft_mag(&flat, 6000.0)).log10();

        assert!(
            bass_delta > 6.0,
            "the requested bass boost must reach the output past the bass limiter, got {bass_delta:.2} dB"
        );
        assert!(
            mid_delta > -0.5,
            "a bass boost must not duck the vocal band, got {mid_delta:.2} dB"
        );
        assert!(
            high_delta > 4.0,
            "the treble boost must arrive untouched, got {high_delta:.2} dB"
        );

        let fundamental = dft_mag(&boosted, 55.0);
        for harmonic in [110.0, 165.0, 220.0, 275.0] {
            let thd = 20.0 * (dft_mag(&boosted, harmonic) / fundamental).log10();
            assert!(
                thd < -50.0,
                "the bass limiter must not generate harmonics: {harmonic} Hz is at {thd:.1} dB"
            );
        }

        // One more +6 dB of preamp must not subtract bass.
        let louder = run(0.22 * 3.98, 0.04 * 2.0, 2.0);
        let bass_under_preamp = 20.0 * (dft_mag(&louder, 55.0) / dft_mag(&boosted, 55.0)).log10();
        assert!(
            bass_under_preamp > -0.2,
            "raising the preamp must not take bass away, got {bass_under_preamp:.2} dB"
        );
    }

    #[test]
    fn bass_priority_yield_stays_distortion_and_imd_free() {
        let sr = 48_000.0f32;
        let sr_f64 = sr as f64;
        let n = 96_000usize;
        let start = 48_000usize;
        let ceiling = 10.0f32.powf(-0.1 / 20.0) as f64;

        let mut lim =
            LookaheadLimiter::new_with_mode(sr, 5.0, 0.5, 100.0, -0.1, LimiterMode::BassSafe);
        lim.set_bass_priority_db(24.0);

        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / sr_f64;
            let s = 2.5 * (std::f64::consts::TAU * 55.0 * t).sin()
                + 0.45 * (std::f64::consts::TAU * 1000.0 * t).sin()
                + 0.12 * (std::f64::consts::TAU * 6000.0 * t).sin();
            let (l, _) = lim.process(s as f32, s as f32);
            assert!(
                (l as f64).abs() <= ceiling + 1e-3,
                "output exceeded ceiling: {l}"
            );
            out.push(l);
        }

        let dft_mag = |freq: f64| -> f64 {
            let len = (n - start) as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (idx, &x) in out[start..].iter().enumerate() {
                let t = (start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len
        };

        let f_bass = dft_mag(55.0);
        for h in [110.0, 165.0, 220.0] {
            let hd = 20.0 * (dft_mag(h) / f_bass).log10();
            assert!(
                hd < -45.0,
                "bass priority limiting on dense multi-tone must keep harmonics negligible: {h} Hz is at {hd:.1} dB"
            );
        }
        let f_vocal = dft_mag(1000.0);
        let imd = 20.0 * ((dft_mag(945.0) + dft_mag(1055.0)).max(1e-9) / f_vocal).log10();
        assert!(
            imd < -40.0,
            "slow yield must keep vocal IMD negligible (< -40 dB), got {imd:.1} dB"
        );

        // Pure bass tone at +24 dB priority must remain distortion-free (< -55 dB THD).
        lim.reset();
        let mut pure = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / sr_f64;
            let s = (2.5 * (std::f64::consts::TAU * 55.0 * t).sin()) as f32;
            pure.push(lim.process(s, s).0);
        }
        let pure_dft = |freq: f64| -> f64 {
            let len = (n - start) as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (idx, &x) in pure[start..].iter().enumerate() {
                let t = (start + idx) as f64 / sr_f64;
                let ph = std::f64::consts::TAU * freq * t;
                re += x as f64 * ph.cos();
                im += x as f64 * ph.sin();
            }
            (re * re + im * im).sqrt() * 2.0 / len
        };
        let p_fund = pure_dft(55.0).max(1e-12);
        let p_harm: f64 = (2..=8).map(|h| pure_dft(55.0 * h as f64).powi(2)).sum();
        let p_thd = 20.0 * (p_harm.sqrt() / p_fund).log10();
        assert!(
            p_thd < -55.0,
            "pure bass tone with +24 dB priority must stay < -55 dB THD, got {p_thd:.1} dB"
        );
    }
}
