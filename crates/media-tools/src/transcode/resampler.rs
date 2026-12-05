//! Windowed-sinc resampling: batch and streaming forms of one kernel.

// ── Resampling ──────────────────────────────────────────────────────────────

/// Half the sinc kernel width, in source samples. 24 zero crossings is a
/// deliberate quality/latency trade-off for offline export; the kernel is
/// evaluated ahead of time and windowed with Blackman-Harris.
const RESAMPLE_HALF_TAPS: isize = 24;

/// Kernel weights for one output frame at fractional source `position`,
/// written into the reused `weights` scratch (normalised to sum to one).
/// Shared by the batch and streaming resamplers so both produce
/// bit-identical output.
fn compute_weights(position: f64, cutoff: f64, weights: &mut Vec<f64>) {
    let centre = position.floor() as isize;
    let first = centre - RESAMPLE_HALF_TAPS + 1;
    let last = centre + RESAMPLE_HALF_TAPS;
    weights.clear();
    let mut sum = 0.0f64;
    for tap in first..=last {
        let distance = position - tap as f64;
        if distance.abs() > RESAMPLE_HALF_TAPS as f64 {
            weights.push(0.0);
            continue;
        }
        let sinc = if distance.abs() < 1e-12 {
            1.0
        } else {
            let x = std::f64::consts::PI * distance * cutoff;
            x.sin() / x
        };
        // Blackman-Harris over the kernel support.
        let normalised = (distance / RESAMPLE_HALF_TAPS as f64 + 1.0) * 0.5;
        let window = 0.35875 - 0.48829 * (std::f64::consts::TAU * normalised).cos()
            + 0.14128 * (2.0 * std::f64::consts::TAU * normalised).cos()
            - 0.01168 * (3.0 * std::f64::consts::TAU * normalised).cos();
        let weight = sinc * cutoff * window;
        weights.push(weight);
        sum += weight;
    }
    if sum.abs() > 1e-12 {
        for weight in weights.iter_mut() {
            *weight /= sum;
        }
    }
}

/// Streaming windowed-sinc resampler with the same kernel as
/// [`resample_interleaved`], fed chunk by chunk.
///
/// An output frame needs source taps up to `centre + RESAMPLE_HALF_TAPS`,
/// so `push` emits every frame whose window has fully arrived and keeps
/// the rest buffered (bounded by one decoder chunk plus the kernel);
/// `finish` emits the tail with the batch version's edge clamping.
/// Memory stays O(chunk), not O(track): a one-hour 192 kHz export no
/// longer materialises ~2.7 GB of samples (nor a second copy resampled).
pub(super) struct StreamResampler {
    channels: usize,
    ratio: f64,
    cutoff: f64,
    /// Interleaved source samples starting at absolute frame `start_frame`.
    pending: Vec<f32>,
    start_frame: u64,
    next_out: u64,
    total_frames: u64,
    weights: Vec<f64>,
}

impl StreamResampler {
    pub(super) fn new(channels: usize, source_rate: u32, target_rate: u32) -> Self {
        let ratio = target_rate as f64 / source_rate as f64;
        Self {
            channels,
            ratio,
            cutoff: ratio.min(1.0) * 0.96,
            pending: Vec::new(),
            start_frame: 0,
            next_out: 0,
            total_frames: 0,
            weights: Vec::with_capacity((2 * RESAMPLE_HALF_TAPS + 1) as usize),
        }
    }

    /// Feed source frames; returns every output frame now computable.
    pub(super) fn push(&mut self, samples: &[f32]) -> Vec<f32> {
        self.pending.extend_from_slice(samples);
        self.total_frames += (samples.len() / self.channels) as u64;
        let mut out = Vec::new();
        self.emit_ready(&mut out, false);
        self.trim_consumed();
        out
    }

    /// Emit the remaining tail (edge-clamped like the batch version).
    pub(super) fn finish(&mut self) -> Vec<f32> {
        let mut out = Vec::new();
        self.emit_ready(&mut out, true);
        out
    }

    fn emit_ready(&mut self, out: &mut Vec<f32>, finishing: bool) {
        if self.total_frames == 0 {
            return;
        }
        let target_total = if finishing {
            (self.total_frames as f64 * self.ratio).round().max(1.0) as u64
        } else {
            u64::MAX
        };
        while self.next_out < target_total {
            let position = self.next_out as f64 / self.ratio;
            let centre = position.floor() as i64;
            if !finishing && centre + RESAMPLE_HALF_TAPS as i64 >= self.total_frames as i64 {
                break;
            }
            self.emit_frame(position, out);
            self.next_out += 1;
        }
    }

    fn emit_frame(&mut self, position: f64, out: &mut Vec<f32>) {
        compute_weights(position, self.cutoff, &mut self.weights);
        let centre = position.floor() as i64;
        let first = centre - RESAMPLE_HALF_TAPS as i64 + 1;
        let last_idx = self.total_frames as i64 - 1;
        for channel in 0..self.channels {
            let mut value = 0.0f64;
            for (index, tap) in (first..=(centre + RESAMPLE_HALF_TAPS as i64)).enumerate() {
                // Replicate the edge sample instead of dropping the tap
                // (keeps DC exact at the ends, as the batch version did).
                let tap = tap.clamp(0, last_idx);
                let pending_idx =
                    (tap as u64 - self.start_frame) as usize * self.channels + channel;
                let sample = self.pending.get(pending_idx).copied().unwrap_or(0.0) as f64;
                value += sample * self.weights[index];
            }
            out.push(value.clamp(-1.0, 1.0) as f32);
        }
    }

    /// Drop source frames no future output frame can touch.
    fn trim_consumed(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let next_position = self.next_out as f64 / self.ratio;
        let keep_from =
            ((next_position.floor() as i64) - RESAMPLE_HALF_TAPS as i64 + 1).max(0) as u64;
        if keep_from > self.start_frame {
            let drop_frames = (keep_from - self.start_frame) as usize;
            let drop_samples = (drop_frames * self.channels).min(self.pending.len());
            self.pending.drain(..drop_samples);
            self.start_frame = keep_from;
        }
    }
}

/// Resample interleaved audio with a windowed-sinc low-pass filter.
///
/// This is not a linear interpolator dressed up as a resampler: every output
/// sample sums the source samples around its fractional position through a
/// sinc kernel, scaled to the lower Nyquist frequency when downsampling. A
/// Blackman-Harris window suppresses the truncation sidelobes. The function is
/// deterministic and allocation-bounded, and is covered by tests for DC level,
/// frequency preservation and frame count. Implemented on
/// [`StreamResampler`] so batch and streaming exports cannot drift apart.
pub fn resample_interleaved(
    samples: &[f32],
    channels: usize,
    source_rate: u32,
    target_rate: u32,
) -> Vec<f32> {
    if channels == 0 || source_rate == 0 || target_rate == 0 || source_rate == target_rate {
        return samples.to_vec();
    }
    if samples.len() / channels == 0 {
        return Vec::new();
    }
    let mut resampler = StreamResampler::new(channels, source_rate, target_rate);
    let mut out = resampler.push(samples);
    out.extend(resampler.finish());
    out
}
