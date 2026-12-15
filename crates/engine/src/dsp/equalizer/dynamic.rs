//! Frequency-selective dynamic equalizer.
//!
//! Extends parametric EQ with per-band dynamics detection, enabling
//! level-dependent frequency cuts and boosts with zero zipper noise.
//!
//! Each band runs on the Cytomic/Simper trapezoidal SVF
//! ([`crate::dsp::equalizer::SvfFilter`]): frequency/Q updates touch only
//! the tuning coefficients `g/k`, and dynamic gain changes touch only the
//! output tap `k·(G−1)`. The previous implementation recomputed RBJ biquad
//! coefficients every 32 frames and stepped them — the modulation weakness
//! Cytomic's design exists to remove — so a gain change could zipper at
//! sub-block rate and paid transcendental calls on the audio path. Here a
//! sub-block update is one detector pass, one `powf` for the tap, and one
//! SVF pass.

use crate::dsp::dynamics::{
    ChannelLinkMode, DetectionMode, DetectorConfig, DynamicsDetector, SidechainFilter,
};
use crate::dsp::equalizer::types::EqFilterType;
use crate::dsp::equalizer::{SvfFilter, SvfMode};

/// Maximum number of dynamic EQ bands.
pub const MAX_DYNAMIC_EQ_BANDS: usize = 8;

/// Sub-block parameter smoothing interval in frames.
const SUB_BLOCK_FRAMES: usize = 32;

/// Parameters for a single dynamic EQ band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicEqBandParams {
    /// Centre/cutoff frequency in Hz.
    pub frequency: f32,
    /// Filter Q (bandwidth).
    pub q: f32,
    /// Static baseline gain in dB.
    pub static_gain_db: f32,
    /// Maximum dynamic gain change in dB (positive for expansion/boost, negative for compression/cut).
    pub dynamic_gain_db: f32,
    /// Detection threshold in dBFS.
    pub threshold_db: f32,
    /// Compression or expansion ratio (>= 1.0).
    pub ratio: f32,
    /// Attack time in milliseconds.
    pub attack_ms: f32,
    /// Release time in milliseconds.
    pub release_ms: f32,
    /// Maximum dynamic deflection limit in dB (absolute ceiling/floor on dynamic movement).
    pub range_db: f32,
    /// Filter type (Peaking, LowShelf, HighShelf).
    pub filter_type: EqFilterType,
    /// Envelope detector mode (Peak or Rms).
    pub detector_mode: DetectionMode,
    /// Whether this band is enabled.
    pub enabled: bool,
}

impl Default for DynamicEqBandParams {
    fn default() -> Self {
        Self {
            frequency: 1000.0,
            q: 1.414,
            static_gain_db: 0.0,
            dynamic_gain_db: -6.0,
            threshold_db: -20.0,
            ratio: 2.0,
            attack_ms: 10.0,
            release_ms: 80.0,
            range_db: 12.0,
            filter_type: EqFilterType::Peaking,
            detector_mode: DetectionMode::Peak,
            enabled: false,
        }
    }
}

/// Build a dynamic EQ band from its serialized form.
///
/// Lives here rather than in the `config` crate because the dependency runs
/// the other way: `config` knows the file format, the engine knows the DSP.
/// Fields the config does not carry take their [`DynamicEqBandParams`]
/// defaults — notably `detector_mode`, which is a runtime tuning knob rather
/// than something a config file should be pinning by default.
impl From<&config::DynamicEqBandConfig> for DynamicEqBandParams {
    fn from(c: &config::DynamicEqBandConfig) -> Self {
        let d = Self::default();
        Self {
            frequency: c.frequency,
            q: c.q,
            static_gain_db: c.static_gain_db,
            dynamic_gain_db: c.dynamic_gain_db,
            threshold_db: c.threshold_db,
            ratio: c.ratio,
            attack_ms: c.attack_ms,
            release_ms: c.release_ms,
            range_db: c.range_db,
            filter_type: c.filter_type.into(),
            detector_mode: d.detector_mode,
            enabled: c.enabled,
        }
    }
}

/// Build a [`config::DynamicEqBandConfig`] from a DSP band parameter set.
///
/// The inverse of [`DynamicEqBandParams::from`], used by the command handlers
/// to mirror a live edit back into `EngineConfig` so a generation rebuild
/// preserves it. The one field the config does not carry,
/// `detector_mode`, has nowhere to go — a rebuild therefore restores that
/// band to the default detector rather than preserving the runtime choice.
/// That is a real (if narrow) limitation of the serialized form, and is why
/// the config round-trip is documented as one-way-with-a-default rather than
/// claimed lossless.
impl From<&DynamicEqBandParams> for config::DynamicEqBandConfig {
    fn from(p: &DynamicEqBandParams) -> Self {
        Self {
            enabled: p.enabled,
            filter_type: p.filter_type.into(),
            frequency: p.frequency,
            static_gain_db: p.static_gain_db,
            dynamic_gain_db: p.dynamic_gain_db,
            threshold_db: p.threshold_db,
            ratio: p.ratio,
            attack_ms: p.attack_ms,
            release_ms: p.release_ms,
            range_db: p.range_db,
            q: p.q,
        }
    }
}

/// A single dynamic EQ band processor with dedicated detector and SVF core.
#[derive(Debug, Clone)]
pub struct DynamicEqBand {
    params: DynamicEqBandParams,
    detector: DynamicsDetector,
    svf_l: SvfFilter<f64>,
    svf_r: SvfFilter<f64>,
    /// Detectors for channels 2..MAX_CHANNELS (front pair uses the stereo
    /// `detector`). Each extra detector only ever sees its own channel
    /// (fed duplicated), so its left envelope is that channel's envelope.
    detector_extra: Vec<DynamicsDetector>,
    /// SVF cores for channels 2..MAX_CHANNELS.
    svf_extra: Vec<SvfFilter<f64>>,
    /// One smoothed gain for the whole band, every channel — the dynamic
    /// analogue of the stereo MaxLinked detector: in a >2-channel stream
    /// the gain is derived from the loudest channel's envelope and applied
    /// to all of them, so a centre-channel resonance cannot pump the
    /// surrounds independently.
    current_gain_db: f32,
    sample_rate: f32,
}

/// Detector configuration for a band (shared by the front-pair detector
/// and every extra-channel detector).
fn detector_config(params: &DynamicEqBandParams) -> DetectorConfig {
    DetectorConfig {
        detection_mode: params.detector_mode,
        link_mode: ChannelLinkMode::MaxLinked,
        attack_ms: params.attack_ms,
        release_ms: params.release_ms,
        hold_ms: 0.0,
        rms_window_ms: 20.0,
        lookahead_samples: 0,
        sidechain_filter: SidechainFilter::BandPass {
            freq: params.frequency,
            q: params.q,
        },
    }
}

/// Map the band's filter type to the SVF mode that realises it.
fn svf_mode(filter_type: EqFilterType) -> SvfMode {
    match filter_type {
        EqFilterType::Peaking => SvfMode::Peaking,
        EqFilterType::LowShelf => SvfMode::LowShelf,
        EqFilterType::HighShelf => SvfMode::HighShelf,
        EqFilterType::LowPass => SvfMode::LowPass,
        EqFilterType::HighPass => SvfMode::HighPass,
        EqFilterType::Bandpass => SvfMode::BandPass,
        EqFilterType::Notch => SvfMode::Notch,
        EqFilterType::AllPass => SvfMode::AllPass,
    }
}

/// One-pole smoothing step for a sub-block of `frames`, from a time constant.
fn subblock_alpha(tau_ms: f32, sample_rate: f32, frames: usize) -> f32 {
    let tau_secs = (tau_ms.max(0.01) / 1000.0).max(1e-6);
    let denom = (tau_secs * sample_rate.max(1.0)) as f64;
    if denom <= 0.0 || !denom.is_finite() {
        return 1.0;
    }
    (1.0 - (-(frames as f64) / denom).exp()).clamp(0.0, 1.0) as f32
}

impl DynamicEqBand {
    /// Construct a new dynamic EQ band for the given sample rate.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let params = DynamicEqBandParams::default();
        let det_config = detector_config(&params);

        let mut band = Self {
            params,
            detector: DynamicsDetector::new(sr, det_config.clone()),
            svf_l: SvfFilter::new(sr as f64),
            svf_r: SvfFilter::new(sr as f64),
            detector_extra: (0..crate::buffer::MAX_CHANNELS - 2)
                .map(|_| DynamicsDetector::new(sr, det_config.clone()))
                .collect(),
            svf_extra: (0..crate::buffer::MAX_CHANNELS - 2)
                .map(|_| SvfFilter::new(sr as f64))
                .collect(),
            current_gain_db: params.static_gain_db,
            sample_rate: sr,
        };
        band.reconfigure();
        band
    }

    /// Set parameters for this band.
    pub fn set_params(&mut self, params: DynamicEqBandParams) {
        self.params = params;
        self.reconfigure();
    }

    /// Current parameters.
    pub fn params(&self) -> &DynamicEqBandParams {
        &self.params
    }

    /// Set sample rate and recompute filter parameters.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.detector.set_sample_rate(self.sample_rate);
        for detector in &mut self.detector_extra {
            detector.set_sample_rate(self.sample_rate);
        }
        self.reconfigure();
    }

    /// Reset internal filter and detector states.
    pub fn reset(&mut self) {
        self.detector.reset();
        for detector in &mut self.detector_extra {
            detector.reset();
        }
        self.svf_l.reset();
        self.svf_r.reset();
        for svf in &mut self.svf_extra {
            svf.reset();
        }
        self.current_gain_db = self.params.static_gain_db;
        self.apply_tuning();
        self.apply_gain(self.current_gain_db);
    }

    /// Reconfigure detector and filters from active params.
    fn reconfigure(&mut self) {
        let det_config = detector_config(&self.params);
        self.detector.set_config(det_config.clone());
        for detector in &mut self.detector_extra {
            detector.set_config(det_config.clone());
        }
        self.current_gain_db = self.params.static_gain_db;
        self.apply_tuning();
        self.apply_gain(self.current_gain_db);
    }

    /// Push frequency/Q into every SVF core (state is preserved, so a
    /// freq/Q edit cannot click).
    fn apply_tuning(&mut self) {
        let fc = self.params.frequency as f64;
        let q = self.params.q as f64;
        self.svf_l.set_params(fc, q);
        self.svf_r.set_params(fc, q);
        for svf in &mut self.svf_extra {
            svf.set_params(fc, q);
        }
    }

    /// Push dynamic gain into every SVF core. Disabled bands force 0 dB —
    /// a disabled band is a passthrough, not a silent zero.
    fn apply_gain(&mut self, gain_db: f32) {
        let db = if self.params.enabled { gain_db } else { 0.0 };
        self.svf_l.set_gain_db(db as f64);
        self.svf_r.set_gain_db(db as f64);
        for svf in &mut self.svf_extra {
            svf.set_gain_db(db as f64);
        }
    }

    /// Derive this sub-block's smoothed gain from its peak detector
    /// envelope and push it into every SVF core. Shared by the stereo and
    /// multichannel block paths so the gain law exists exactly once.
    fn advance_gain(&mut self, chunk_env_max: f32, chunk_len: usize) {
        let ratio = self.params.ratio.max(1.0);
        let thresh_db = self.params.threshold_db;
        let range_db = self.params.range_db.abs();
        let dynamic_gain_db = self.params.dynamic_gain_db;

        let env_db = if chunk_env_max.is_finite() && chunk_env_max > 1e-6 {
            20.0 * chunk_env_max.log10()
        } else {
            -120.0
        };

        let target_gain_db = if env_db > thresh_db {
            let overshoot = env_db - thresh_db;
            let delta = overshoot * (1.0 - 1.0 / ratio);
            let clamped_delta = delta.min(range_db);
            if dynamic_gain_db < 0.0 {
                self.params.static_gain_db - clamped_delta
            } else {
                self.params.static_gain_db + clamped_delta
            }
        } else {
            self.params.static_gain_db
        };

        let target_gain_db = if target_gain_db.is_finite() {
            target_gain_db.clamp(
                self.params.static_gain_db - range_db,
                self.params.static_gain_db + range_db,
            )
        } else {
            self.params.static_gain_db
        };

        // Smooth the gain in *parameter* space with coefficients derived
        // from the specified attack/release (one-pole per sub-block),
        // then push it through the SVF tap. The previous fixed
        // `alpha = 0.5` ignored attack/release entirely.
        if !self.current_gain_db.is_finite() {
            self.current_gain_db = self.params.static_gain_db;
        }
        let is_attacking = if self.params.dynamic_gain_db < 0.0 {
            target_gain_db < self.current_gain_db
        } else {
            target_gain_db > self.current_gain_db
        };
        let alpha = if is_attacking {
            subblock_alpha(self.params.attack_ms, self.sample_rate, chunk_len)
        } else {
            subblock_alpha(self.params.release_ms, self.sample_rate, chunk_len)
        };
        self.current_gain_db += alpha * (target_gain_db - self.current_gain_db);
        self.apply_gain(self.current_gain_db);
    }

    /// Process a stereo block of audio through this band.
    pub fn process_block(
        &mut self,
        left: &mut [f64],
        right: &mut [f64],
        ext_sc: Option<(&[f32], &[f32])>,
    ) {
        if !self.params.enabled {
            return;
        }

        let n = left.len().min(right.len());

        let mut offset = 0;
        while offset < n {
            let chunk_len = (n - offset).min(SUB_BLOCK_FRAMES);

            // 1. Process detector over this chunk to find peak envelope
            let mut chunk_env_max = 0.0f32;
            for i in offset..offset + chunk_len {
                let l_sample = if left[i].is_finite() {
                    left[i] as f32
                } else {
                    0.0
                };
                let r_sample = if right[i].is_finite() {
                    right[i] as f32
                } else {
                    0.0
                };
                let sc = ext_sc.map(|(sl, sr)| {
                    let sl_f = if sl[i].is_finite() { sl[i] } else { 0.0 };
                    let sr_f = if sr[i].is_finite() { sr[i] } else { 0.0 };
                    (sl_f, sr_f)
                });
                let (el, er) = self.detector.process_frame(l_sample, r_sample, sc);
                let frame_max = if el.is_finite() && er.is_finite() {
                    el.max(er)
                } else {
                    0.0
                };
                chunk_env_max = chunk_env_max.max(frame_max);
            }

            // 2. Derive dynamic gain for this sub-block
            self.advance_gain(chunk_env_max, chunk_len);

            // 3. Filter this sub-block through the SVF cores. Gain changes
            // only scale the tap, so no coefficient recomputation happens
            // here (the audio-thread cost of the old design).
            let mode = svf_mode(self.params.filter_type);
            SvfFilter::process_stereo_block(
                &mut self.svf_l,
                &mut self.svf_r,
                &mut left[offset..offset + chunk_len],
                &mut right[offset..offset + chunk_len],
                mode,
            );

            offset += chunk_len;
        }
    }

    /// Process a planar block of any channel count through this band.
    ///
    /// Two channels delegates to [`Self::process_block`] untouched. Beyond
    /// the front pair, every channel is detected by its own detector and
    /// filtered by its own SVF, but the *gain* stays single and linked:
    /// it is derived from the loudest channel's envelope over the
    /// sub-block and applied to every channel — the multichannel reading
    /// of the stereo MaxLinked detector, so the front pair's behaviour is
    /// preserved and a centre resonance moves the whole band together.
    pub fn process_planes_block(&mut self, planes: &mut [&mut [f64]]) {
        if !self.params.enabled {
            return;
        }
        let channels = planes.len();
        if channels == 0 {
            return;
        }
        if channels == 2 {
            let (front, rest) = planes.split_at_mut(1);
            self.process_block(front[0], rest[0], None);
            return;
        }
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        let mut offset = 0;
        while offset < n {
            let chunk_len = (n - offset).min(SUB_BLOCK_FRAMES);

            let mut chunk_env_max = 0.0f32;
            for i in offset..offset + chunk_len {
                let sample = |ch: usize| {
                    let v = planes[ch][i];
                    if v.is_finite() {
                        v as f32
                    } else {
                        0.0
                    }
                };
                if channels >= 2 {
                    let (el, er) = self.detector.process_frame(sample(0), sample(1), None);
                    if el.is_finite() && er.is_finite() {
                        chunk_env_max = chunk_env_max.max(el.max(er));
                    }
                } else {
                    let (el, _) = self.detector.process_frame(sample(0), sample(0), None);
                    if el.is_finite() {
                        chunk_env_max = chunk_env_max.max(el);
                    }
                }
                for ch in 2..channels {
                    let (e, _) =
                        self.detector_extra[ch - 2].process_frame(sample(ch), sample(ch), None);
                    if e.is_finite() {
                        chunk_env_max = chunk_env_max.max(e);
                    }
                }
            }

            self.advance_gain(chunk_env_max, chunk_len);

            let mode = svf_mode(self.params.filter_type);
            if channels >= 2 {
                // Split the front pair out of the plane list for the
                // stereo SVF kernel (bit-identical to the stereo path).
                let (front, rest) = planes.split_at_mut(2);
                let (f0, f1) = front.split_at_mut(1);
                SvfFilter::process_stereo_block(
                    &mut self.svf_l,
                    &mut self.svf_r,
                    &mut f0[0][offset..offset + chunk_len],
                    &mut f1[0][offset..offset + chunk_len],
                    mode,
                );
                for (idx, plane) in rest.iter_mut().enumerate() {
                    self.svf_extra[idx].process_block(&mut plane[offset..offset + chunk_len], mode);
                }
            } else {
                self.svf_l
                    .process_block(&mut planes[0][offset..offset + chunk_len], mode);
            }

            offset += chunk_len;
        }
    }
}

/// Multi-band dynamic equalizer.
#[derive(Debug, Clone)]
pub struct DynamicEq {
    bands: Vec<DynamicEqBand>,
    sample_rate: f32,
    enabled: bool,
}

impl DynamicEq {
    /// Construct a new dynamic EQ processor with default bands.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let mut bands = Vec::with_capacity(MAX_DYNAMIC_EQ_BANDS);
        for _ in 0..MAX_DYNAMIC_EQ_BANDS {
            bands.push(DynamicEqBand::new(sr));
        }
        Self {
            bands,
            sample_rate: sr,
            enabled: true,
        }
    }

    /// Set overall enabled state.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Whether dynamic EQ is enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Access a band by index.
    pub fn band_mut(&mut self, index: usize) -> Option<&mut DynamicEqBand> {
        self.bands.get_mut(index)
    }

    /// Access a band by index (read-only).
    pub fn band(&self, index: usize) -> Option<&DynamicEqBand> {
        self.bands.get(index)
    }

    /// Total band count.
    pub fn band_count(&self) -> usize {
        self.bands.len()
    }

    /// Set sample rate across all bands.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        for band in &mut self.bands {
            band.set_sample_rate(self.sample_rate);
        }
    }

    /// Reset internal filter and detector states across all bands.
    pub fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
    }

    /// Process a stereo block of audio through all active dynamic EQ bands.
    pub fn process_block(
        &mut self,
        left: &mut [f64],
        right: &mut [f64],
        ext_sc: Option<(&[f32], &[f32])>,
    ) {
        if !self.enabled {
            return;
        }
        for band in &mut self.bands {
            band.process_block(left, right, ext_sc);
        }
    }

    /// Process a planar block of any channel count through all bands.
    /// Two channels delegates to [`Self::process_block`] (no sidechain).
    pub fn process_planes_block(&mut self, planes: &mut [&mut [f64]]) {
        if !self.enabled {
            return;
        }
        for band in &mut self.bands {
            band.process_planes_block(planes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multichannel_planes_cut_every_channel() {
        // One linked gain from the loudest envelope: with the same loud
        // 1 kHz tone on every plane, the centre channel must be cut just
        // like the front pair (a front-pair-only band would leave it).
        let sample_rate = 48_000.0;
        let mut dyn_eq = DynamicEq::new(sample_rate);
        if let Some(b) = dyn_eq.band_mut(0) {
            b.set_params(DynamicEqBandParams {
                frequency: 1000.0,
                q: 1.414,
                static_gain_db: 0.0,
                dynamic_gain_db: -12.0,
                threshold_db: -20.0,
                ratio: 4.0,
                attack_ms: 1.0,
                release_ms: 50.0,
                range_db: 12.0,
                filter_type: EqFilterType::Peaking,
                detector_mode: DetectionMode::Peak,
                enabled: true,
            });
        }
        let n = 2048;
        let make_plane = || {
            (0..n)
                .map(|i| {
                    (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sample_rate as f64).sin()
                })
                .collect::<Vec<f64>>()
        };
        let mut p0 = make_plane();
        let mut p1 = make_plane();
        let mut p2 = make_plane();
        let mut p3 = make_plane();
        let mut refs: [&mut [f64]; 4] = [&mut p0, &mut p1, &mut p2, &mut p3];
        dyn_eq.process_planes_block(&mut refs);
        for (ch, plane) in [&p0, &p1, &p2, &p3].iter().enumerate() {
            let peak = plane[n / 2..]
                .iter()
                .map(|s| s.abs())
                .fold(0.0f64, f64::max);
            assert!(
                peak < 0.8,
                "channel {ch} must be dynamically cut above threshold: {peak}"
            );
        }
    }

    #[test]
    fn test_dynamic_eq_cut_above_threshold() {
        let sample_rate = 48_000.0;
        let mut dyn_eq = DynamicEq::new(sample_rate);

        // Configure band 0 for dynamic cut at 1 kHz
        if let Some(b) = dyn_eq.band_mut(0) {
            b.set_params(DynamicEqBandParams {
                frequency: 1000.0,
                q: 1.414,
                static_gain_db: 0.0,
                dynamic_gain_db: -12.0,
                threshold_db: -20.0,
                ratio: 4.0,
                attack_ms: 1.0,
                release_ms: 50.0,
                range_db: 12.0,
                filter_type: EqFilterType::Peaking,
                detector_mode: DetectionMode::Peak,
                enabled: true,
            });
        }

        // Test with a low-level 1 kHz signal (below threshold: -30 dBFS -> peak ~0.03)
        let mut quiet_l: Vec<f64> = (0..1024)
            .map(|i| {
                0.03 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sample_rate as f64).sin()
            })
            .collect();
        let mut quiet_r = quiet_l.clone();
        dyn_eq.process_block(&mut quiet_l, &mut quiet_r, None);

        // Max amplitude of quiet signal should remain essentially unchanged (~0.03)
        let max_quiet = quiet_l[512..]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f64, f64::max);
        assert!(
            (max_quiet - 0.03).abs() < 0.005,
            "Quiet signal should not trigger dynamic cut"
        );

        // Test with a high-level 1 kHz signal (above threshold: 0 dBFS -> peak 1.0)
        let mut loud_l: Vec<f64> = (0..2048)
            .map(|i| {
                1.0 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sample_rate as f64).sin()
            })
            .collect();
        let mut loud_r = loud_l.clone();
        dyn_eq.process_block(&mut loud_l, &mut loud_r, None);

        // Max amplitude in steady state should be reduced (dynamic cut of ~6-12 dB)
        let max_loud = loud_l[1024..]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f64, f64::max);
        assert!(
            max_loud < 0.8,
            "Dynamic cut must attenuate 1kHz signal above threshold (got {max_loud})"
        );
    }

    #[test]
    fn test_dynamic_eq_boost_above_threshold() {
        let sample_rate = 48_000.0;
        let mut dyn_eq = DynamicEq::new(sample_rate);

        // Configure band 0 for dynamic boost (+6 dB) at 1 kHz
        if let Some(b) = dyn_eq.band_mut(0) {
            b.set_params(DynamicEqBandParams {
                frequency: 1000.0,
                q: 1.414,
                static_gain_db: 0.0,
                dynamic_gain_db: 6.0,
                threshold_db: -20.0,
                ratio: 2.0,
                attack_ms: 1.0,
                release_ms: 50.0,
                range_db: 6.0,
                filter_type: EqFilterType::Peaking,
                detector_mode: DetectionMode::Peak,
                enabled: true,
            });
        }

        // Test with a signal above threshold (0.5 peak -> -6 dBFS)
        let mut loud_l: Vec<f64> = (0..2048)
            .map(|i| {
                0.5 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sample_rate as f64).sin()
            })
            .collect();
        let mut loud_r = loud_l.clone();
        dyn_eq.process_block(&mut loud_l, &mut loud_r, None);

        let max_loud = loud_l[1024..]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f64, f64::max);
        assert!(
            max_loud > 0.55,
            "Dynamic boost must increase 1kHz signal above threshold (got {max_loud})"
        );
    }

    #[test]
    fn test_dynamic_eq_disabled_is_passthrough() {
        let sample_rate = 48_000.0;
        let mut dyn_eq = DynamicEq::new(sample_rate);
        dyn_eq.set_enabled(false);

        let mut l: Vec<f64> = (0..512).map(|i| (i as f64 * 0.01).sin()).collect();
        let mut r = l.clone();
        let original_l = l.clone();
        dyn_eq.process_block(&mut l, &mut r, None);

        for (a, b) in l.iter().zip(original_l.iter()) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn test_dynamic_eq_non_finite_rejection() {
        let sample_rate = 48_000.0;
        let mut dyn_eq = DynamicEq::new(sample_rate);
        if let Some(b) = dyn_eq.band_mut(0) {
            b.set_params(DynamicEqBandParams {
                frequency: 1000.0,
                q: 1.414,
                static_gain_db: 0.0,
                dynamic_gain_db: -6.0,
                threshold_db: -20.0,
                ratio: 2.0,
                attack_ms: 1.0,
                release_ms: 50.0,
                range_db: 6.0,
                filter_type: EqFilterType::Peaking,
                detector_mode: DetectionMode::Peak,
                enabled: true,
            });
        }
        dyn_eq.set_enabled(true);

        // Feed block containing NaNs
        let mut l = vec![f64::NAN; 64];
        let mut r = vec![f64::NAN; 64];
        dyn_eq.process_block(&mut l, &mut r, None);

        // Output must be finite
        for (&a, &b) in l.iter().zip(r.iter()) {
            assert!(a.is_finite() && b.is_finite());
        }

        // Subsequent valid block must process normally without state poisoning
        let mut valid_l = vec![0.5; 64];
        let mut valid_r = vec![0.5; 64];
        dyn_eq.process_block(&mut valid_l, &mut valid_r, None);
        for (&a, &b) in valid_l.iter().zip(valid_r.iter()) {
            assert!(a.is_finite() && b.is_finite());
        }
    }

    #[test]
    fn dynamic_eq_boost_uses_attack_on_onset() {
        let sample_rate = 48_000.0;
        let mut band = DynamicEqBand::new(sample_rate);
        band.set_params(DynamicEqBandParams {
            frequency: 1000.0,
            q: 1.0,
            static_gain_db: 0.0,
            dynamic_gain_db: 6.0, // dynamic boost
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 1.0,    // fast attack (1 ms)
            release_ms: 200.0, // slow release (200 ms)
            range_db: 6.0,
            filter_type: EqFilterType::Peaking,
            detector_mode: DetectionMode::Peak,
            enabled: true,
        });

        // Feed a loud burst (0 dBFS sine) for 20 ms (~960 samples)
        let n = 960;
        let mut l: Vec<f64> = (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * 1000.0 * (i as f64) / 48_000.0).sin())
            .collect();
        let mut r = l.clone();
        band.process_block(&mut l, &mut r, None);

        // With a 1 ms attack, dynamic gain should rapidly approach +4 to +6 dB within 20 ms
        let gain = band.current_gain_db;
        assert!(
            gain > 3.0,
            "Dynamic boost must ramp up quickly with 1ms attack time (got {gain} dB)"
        );
    }
}
