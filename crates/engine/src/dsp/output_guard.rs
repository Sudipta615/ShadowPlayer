//! Last-resort output peak guard.
//!
//! The look-ahead limiter is the primary protection. While it is enabled it
//! holds the final signal at the negotiated ceiling, and its output reaches
//! the backend byte for byte — the ceiling the UI reports is the ceiling that
//! ships. But the limiter can be switched off, and every output backend then
//! hard-clamps a sample to ±1.0. **That clamp is audible distortion**, and it
//! is the exact failure this module exists to prevent.
//!
//! The guard runs only while the limiter is disabled:
//!
//! * It is bit-exact identity for `|x| ≤ 0.98` (−0.18 dBFS). Ordinary
//!   full-scale material, and everything below it, passes unchanged.
//! * Above the knee it is a C¹ saturating curve that approaches ±1.0 and
//!   never exceeds it. The slope at the knee is exactly 1, so there is no kink
//!   at the point where it starts working.
//! * It is stateless and branch-cheap: one compare on the common path and one
//!   divide only for samples that would otherwise have clipped.
//!
//! Bit-perfect and DoP output bypass the whole final stage (see
//! `process_final_limiter`), so a bit-perfect stream is untouched. The guard
//! does not replace the limiter: it has no threshold, no look-ahead and no
//! release, so it compresses every over-full-scale peak rather than riding the
//! programme level. It is the safety net under the limiter, not the limiter.

/// The level above which the guard starts shaping, in linear amplitude.
///
/// 0.98 is −0.18 dBFS: close enough to full scale that no normal signal is
/// altered, low enough to leave the guard a usable knee. Because the guard
/// only runs with the limiter disabled, it cannot re-shape a limiter's
/// negotiated ceiling.
pub const GUARD_KNEE: f32 = 0.98;

/// Shape one output sample so it can never exceed ±1.0.
///
/// Identity for `|sample| ≤ [`GUARD_KNEE`]. Above it:
///
/// ```text
/// d = (|x| − knee) / (1 − knee)
/// y = sign(x) · (knee + (1 − knee) · d / (1 + d))
/// ```
///
/// `d / (1 + d)` is 0 at the knee, has derivative 1 there (so the curve is
/// C¹), and tends to 1 as `d → ∞` (so the output tends to ±1.0 and cannot
/// exceed it). A rational function is used instead of `tanh` because this
/// runs per sample on the audio thread and the overs are by definition the
/// loudest part of the signal.
#[inline]
pub fn guard_sample(sample: f32) -> f32 {
    let magnitude = sample.abs();
    if magnitude <= GUARD_KNEE {
        return sample;
    }
    let over = (magnitude - GUARD_KNEE) / (1.0 - GUARD_KNEE);
    // `over` is +∞ only for an infinite input; the audio path contains
    // non-finite values upstream, but returning the asymptote here keeps the
    // guard total rather than producing `∞/∞ = NaN`.
    let shaped = if over.is_finite() {
        over / (1.0 + over)
    } else {
        1.0
    };
    sample.signum() * (GUARD_KNEE + (1.0 - GUARD_KNEE) * shaped)
}

/// Shape a stereo pair.
#[inline]
pub fn guard_stereo(left: f32, right: f32) -> (f32, f32) {
    (guard_sample(left), guard_sample(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_the_knee_is_bit_exact() {
        for sample in [-GUARD_KNEE, -0.5, 0.0, 0.5, GUARD_KNEE, 0.979_999] {
            assert_eq!(
                guard_sample(sample),
                sample,
                "the guard must be bit-exact identity at {sample}"
            );
        }
    }

    #[test]
    fn the_knee_is_continuous_and_starts_with_unit_slope() {
        let eps = 1e-4;
        let below = guard_sample(GUARD_KNEE);
        let above = guard_sample(GUARD_KNEE + eps);
        assert_eq!(below, GUARD_KNEE);
        assert!(
            (above - below - eps).abs() < eps * 0.01,
            "slope at the knee must be 1: rise {} for step {eps}",
            above - below
        );
    }

    #[test]
    fn overs_are_bounded_and_monotonic() {
        let samples = [
            GUARD_KNEE, 0.99, 1.0, 1.1, 1.5, 2.0, 4.0, 12.0, 100.0, 1.0e9,
        ];
        let mut previous = guard_sample(samples[0]);
        for &sample in &samples[1..] {
            let out = guard_sample(sample);
            assert!(
                out > previous,
                "the guard must stay monotonic at {sample}: {out} after {previous}"
            );
            assert!(out <= 1.0, "the guard must never exceed full scale: {out}");
            previous = out;
        }
        // Negative overs are the mirror image.
        for &sample in &samples {
            assert_eq!(guard_sample(-sample), -guard_sample(sample));
        }
    }

    #[test]
    fn a_full_scale_sine_is_barely_touched() {
        // 0 dBFS sample peak → about −0.22 dBFS. The top of the waveform is
        // shaped smoothly; everything below the knee is exact.
        let mut max_in = 0.0f32;
        let mut max_out = 0.0f32;
        for i in 0..48_000 {
            let x = (2.0 * std::f32::consts::PI * 997.0 * i as f32 / 48_000.0).sin();
            max_in = max_in.max(x.abs());
            max_out = max_out.max(guard_sample(x).abs());
        }
        assert_eq!(
            max_out,
            guard_sample(max_in),
            "the guard must only reshape the peak sample"
        );
        assert!(max_out < 1.0, "0 dBFS must stay below full scale");
        assert!(
            max_out > 0.96,
            "the guard must not audibly reduce a full-scale sine: {max_out}"
        );
    }
}
