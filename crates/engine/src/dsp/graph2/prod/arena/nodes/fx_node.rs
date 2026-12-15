//! The creative-effects insert: chorus, flanger, phaser, delay, saturation.
//!
//! These are the sound-design effects rather than the corrective ones. They
//! sit after the stereo stage and before the transport stages (timestretch,
//! volume, seek fade), so a listener hears the modulated signal at the
//! volume they asked for.
//!
//! The node is one arena slot rather than five: the effects run in a fixed
//! order over every channel (the stereo processors keep their stereo
//! calls on the front pair and run duplicated on extra channels), and
//! are engaged one at a time by the user. Keeping them in one slot keeps
//! the chain's shape stable — a new effect does not renumber the stages
//! after it.

use crate::dsp::{
    graph2::prod::arena::node::DspNode,
    pipeline::{DspStageCapability, StageChannelSupport, StagePrecision},
};
use crate::fx::delay::PingPongDelay;
use crate::fx::distortion::{DistortionType, Saturator};
use crate::fx::modulation::{Chorus, Flanger, Phaser};

/// The longest delay the insert can hold, in milliseconds.
///
/// The delay line is allocated once, when the node is built, and never grows:
/// a longer delay would mean an allocation on the audio thread.
const MAX_DELAY_MS: f32 = 2000.0;

/// The creative-effects node.
pub struct FxNode {
    /// The chorus.
    pub chorus: Chorus,
    /// The flanger.
    pub flanger: Flanger,
    /// The phaser.
    pub phaser: Phaser,
    /// The stereo ping-pong delay.
    pub delay: PingPongDelay,
    /// The saturation stage.
    pub saturator: Saturator,

    /// Which effects are engaged.
    pub chorus_enabled: bool,
    pub flanger_enabled: bool,
    pub phaser_enabled: bool,
    pub delay_enabled: bool,
    pub distortion_enabled: bool,

    /// The settings the node was last configured with.
    ///
    /// Kept so the engine's state report can say what the insert is doing
    /// without the node having to be read field by field.
    applied: config::FxConfig,

    /// The delay time in milliseconds, as the user set it.
    ///
    /// The processor holds the delay in samples, so the configured time is
    /// kept here and converted whenever the line is read.
    delay_time_ms: f32,

    /// The rate the node was prepared for.
    sample_rate: f32,

    /// Scratch plane holding the duplicated input for the stereo-only
    /// processors (chorus, ping-pong delay) on a single extra channel.
    dummy_plane: Vec<f32>,
    /// f32 demotion bank for the f64 path (one plane per channel,
    /// preallocated at construction — replaces the old fixed stack
    /// arrays, which capped the f64 path at the front pair).
    scratch_planes: Vec<Vec<f32>>,
}

impl Default for FxNode {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl FxNode {
    /// Build the node for a sample rate.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let max_delay_samples = (MAX_DELAY_MS * 0.001 * sr) as usize + 64;
        Self {
            chorus: Chorus::new(sr),
            flanger: Flanger::new(sr),
            phaser: Phaser::new(sr),
            delay: PingPongDelay::new(max_delay_samples, 1, 0.0),
            saturator: Saturator::new(DistortionType::SoftClipTanh, 1.0),
            chorus_enabled: false,
            flanger_enabled: false,
            phaser_enabled: false,
            delay_enabled: false,
            distortion_enabled: false,
            applied: config::FxConfig::default(),
            delay_time_ms: 250.0,
            sample_rate: sr,
            dummy_plane: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_planes: (0..crate::buffer::MAX_CHANNELS)
                .map(|_| vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES])
                .collect(),
        }
    }

    /// Whether any effect is engaged.
    pub fn is_engaged(&self) -> bool {
        self.chorus_enabled
            || self.flanger_enabled
            || self.phaser_enabled
            || self.delay_enabled
            || self.distortion_enabled
    }

    /// The delay time in samples, clamped to the line's capacity.
    fn delay_samples(&self) -> usize {
        let sr = self.sample_rate.max(1.0);
        let samples = (self.delay_time_ms * 0.001 * sr).round() as usize;
        samples.clamp(1, self.delay_capacity().saturating_sub(2))
    }

    /// The delay line's capacity in samples.
    fn delay_capacity(&self) -> usize {
        self.delay.buffer_len()
    }

    /// The settings the insert is running with.
    pub fn config(&self) -> config::FxConfig {
        self.applied
    }

    /// Apply the insert's settings.
    ///
    /// The whole insert is configured in one go, so the settings can never
    /// disagree with each other (a chorus at one rate and a delay at
    /// another would be a state the UI cannot produce).
    pub fn apply_config(&mut self, config: &config::FxConfig) {
        self.applied = *config;
        let chorus = &config.chorus;
        self.chorus_enabled = chorus.enabled;
        self.chorus.rate_hz = chorus.rate_hz;
        self.chorus.depth_ms = chorus.depth_ms;
        self.chorus.base_delay_ms = chorus.base_delay_ms;
        self.chorus.feedback = chorus.feedback;
        self.chorus.wet = chorus.wet;
        self.chorus.dry = chorus.dry;

        let flanger = &config.flanger;
        self.flanger_enabled = flanger.enabled;
        self.flanger.rate_hz = flanger.rate_hz;
        self.flanger.depth_ms = flanger.depth_ms;
        self.flanger.manual_ms = flanger.manual_ms;
        self.flanger.feedback = flanger.feedback;
        self.flanger.wet = flanger.wet;
        self.flanger.dry = flanger.dry;

        let phaser = &config.phaser;
        self.phaser_enabled = phaser.enabled;
        self.phaser.rate_hz = phaser.rate_hz;
        self.phaser.base_freq_hz = phaser.base_freq_hz;
        self.phaser.sweep_octaves = phaser.sweep_octaves;
        self.phaser.feedback = phaser.feedback;
        self.phaser.stages_count = (phaser.stages as usize).clamp(2, 8);
        self.phaser.wet = phaser.wet;
        self.phaser.dry = phaser.dry;

        let delay = &config.delay;
        self.delay_enabled = delay.enabled;
        self.delay_time_ms = delay.time_ms;
        self.delay.feedback = delay.feedback;
        self.delay.damping = delay.damping;
        self.delay.wet = delay.wet;
        self.delay.dry = delay.dry;

        let distortion = &config.distortion;
        self.distortion_enabled = distortion.enabled;
        self.saturator.distortion_type = match distortion.shape {
            config::DistortionShape::SoftClipTanh => DistortionType::SoftClipTanh,
            config::DistortionShape::SoftClipAtan => DistortionType::SoftClipAtan,
            config::DistortionShape::SoftClipCubic => DistortionType::SoftClipCubic,
            config::DistortionShape::HardClip => DistortionType::HardClip,
            config::DistortionShape::TapeSaturation => DistortionType::TapeSaturation,
            config::DistortionShape::TubeSaturation => DistortionType::TubeSaturation,
            config::DistortionShape::Wavefolder => DistortionType::Wavefolder,
        };
        self.saturator.drive = distortion.drive;
        self.saturator.bias = distortion.bias;
        self.saturator.ceiling = distortion.ceiling;
        self.saturator.wet = distortion.wet;
        self.saturator.dry = distortion.dry;
    }

    /// Run every engaged effect over every plane.
    ///
    /// The front pair keeps the historical stereo calls (chorus and the
    /// ping-pong delay are stereo processors). Each extra channel runs
    /// the same effect chain on its own: the mono processors
    /// (flanger/phaser/saturator `process_plane`) apply directly — their
    /// LFO/state advances per plane exactly as it already did across the
    /// L/R pair — and the stereo processors run with the plane duplicated
    /// into a scratch partner, keeping the left output, so the extra
    /// channel hears the same modulated tail the front pair does.
    fn process_planes_f32(&mut self, planes: &mut [&mut [f32]]) {
        if planes.is_empty() || !self.is_engaged() {
            return;
        }
        let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        if frames == 0 {
            return;
        }
        let mut dummy = std::mem::take(&mut self.dummy_plane);
        let mono_start = if planes.len() >= 2 {
            let (left, right) = planes.split_at_mut(1);
            let left = &mut left[0][..frames];
            let right = &mut right[0][..frames];

            if self.chorus_enabled {
                self.chorus.process_stereo(left, right);
            }
            if self.flanger_enabled {
                self.flanger.process_plane(left);
                self.flanger.process_plane(right);
            }
            if self.phaser_enabled {
                self.phaser.process_plane(left);
                self.phaser.process_plane(right);
            }
            if self.delay_enabled {
                self.delay.delay_samples = self.delay_samples();
                self.delay.process_stereo(left, right);
            }
            if self.distortion_enabled {
                self.saturator.process_plane(left);
                self.saturator.process_plane(right);
            }
            2
        } else {
            0
        };
        for ch in mono_start..planes.len() {
            let plane = &mut planes[ch][..frames];
            if self.chorus_enabled {
                dummy[..frames].copy_from_slice(plane);
                self.chorus.process_stereo(plane, &mut dummy[..frames]);
            }
            if self.flanger_enabled {
                self.flanger.process_plane(plane);
            }
            if self.phaser_enabled {
                self.phaser.process_plane(plane);
            }
            if self.delay_enabled {
                self.delay.delay_samples = self.delay_samples();
                dummy[..frames].copy_from_slice(plane);
                self.delay.process_stereo(plane, &mut dummy[..frames]);
            }
            if self.distortion_enabled {
                self.saturator.process_plane(plane);
            }
        }
        self.dummy_plane = dummy;
    }
}

impl DspNode for FxNode {
    fn capability(&self) -> DspStageCapability {
        DspStageCapability {
            name: "creative_fx",
            channel_support: StageChannelSupport::AllChannels,
            position: "post-stereo",
            stateful: true,
            realtime_safe: true,
            bit_perfect_compatible: false,
            sample_rate_sensitive: true,
            precision: StagePrecision::Any,
        }
    }

    fn is_active(&self) -> bool {
        self.is_engaged()
    }

    /// The insert adds no *latency*: the delay effect's repeat time is part
    /// of its sound, not a pipeline delay the transport has to compensate for.
    fn latency_samples(&self) -> usize {
        0
    }

    fn reset(&mut self) {
        self.chorus.reset();
        self.flanger.reset();
        self.phaser.reset();
        self.delay.reset();
    }

    fn prepare(&mut self, sample_rate: f32, _max_channels: usize) {
        let sr = sample_rate.max(1.0);
        if (sr - self.sample_rate).abs() < f32::EPSILON {
            return;
        }
        // The processors hold their own rate (their delay lines and LFOs are
        // built for it), so a rate change rebuilds them. The settings live in
        // the config, not in the processors, so nothing is lost.
        let chorus = Chorus::new(sr);
        let flanger = Flanger::new(sr);
        let phaser = Phaser::new(sr);
        let max_delay_samples = (MAX_DELAY_MS * 0.001 * sr) as usize + 64;
        self.chorus = chorus;
        self.flanger = flanger;
        self.phaser = phaser;
        self.delay = PingPongDelay::new(max_delay_samples, 1, 0.0);
        self.sample_rate = sr;
        // The rebuild above resets every processor to its construction
        // defaults; reapply the stored settings so a rate change cannot
        // silently disengage an effect the user configured. (The
        // saturator is stateless and needs no rebuild either way.)
        let applied = self.applied;
        self.apply_config(&applied);
    }

    fn process_block_f32(&mut self, planes: &mut [&mut [f32]]) {
        self.process_planes_f32(planes);
    }
    fn process_block_f64(&mut self, planes: &mut [&mut [f64]]) {
        if planes.is_empty() || !self.is_engaged() {
            return;
        }
        let channels = planes.len();
        let frames = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        if frames == 0 || frames > crate::buffer::MAX_AUDIO_BLOCK_FRAMES {
            return;
        }
        // The effect DSP is f32-only, so the f64 path demotes every plane
        // into the preallocated bank, processes, and promotes back —
        // no allocation on the audio path.
        let mut bank = std::mem::take(&mut self.scratch_planes);
        for (ch, plane) in planes.iter().enumerate().take(channels) {
            for i in 0..frames {
                bank[ch][i] = plane[i] as f32;
            }
        }
        {
            let mut views: [&mut [f32]; crate::buffer::MAX_CHANNELS] =
                std::array::from_fn(|_| &mut [][..0]);
            let mut rest = bank.iter_mut();
            for view in views.iter_mut() {
                match rest.next() {
                    Some(plane) => {
                        let end = frames.min(plane.len());
                        *view = &mut plane[..end];
                    }
                    None => break,
                }
            }
            self.process_planes_f32(&mut views[..channels]);
        }
        for (ch, plane) in planes.iter_mut().enumerate().take(channels) {
            for i in 0..frames {
                plane[i] = f64::from(bank[ch][i]);
            }
        }
        self.scratch_planes = bank;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saturating_node() -> FxNode {
        let mut node = FxNode::new(48_000.0);
        let mut cfg = config::FxConfig::default();
        cfg.distortion.enabled = true;
        cfg.distortion.shape = config::DistortionShape::SoftClipTanh;
        cfg.distortion.drive = 2.0;
        cfg.distortion.bias = 0.0;
        cfg.distortion.ceiling = 1.0;
        cfg.distortion.wet = 1.0;
        cfg.distortion.dry = 0.0;
        node.apply_config(&cfg);
        node
    }

    /// The stateless saturator makes the coverage claim exact: every
    /// plane (centre/surrounds included) must land on tanh(drive·x) —
    /// a front-pair-only insert would leave channels 2+ at the dry 0.5.
    #[test]
    fn distortion_reaches_every_channel() {
        let mut node = saturating_node();
        let expected = (0.5f32 * 2.0).tanh();

        let mut p0 = vec![0.5f32; 64];
        let mut p1 = vec![0.5f32; 64];
        let mut p2 = vec![0.5f32; 64];
        let mut p3 = vec![0.5f32; 64];
        let mut refs: [&mut [f32]; 4] = [&mut p0, &mut p1, &mut p2, &mut p3];
        node.process_block_f32(&mut refs);
        for (ch, plane) in [&p0, &p1, &p2, &p3].iter().enumerate() {
            assert!(
                (plane[0] - expected).abs() < 1e-6,
                "f32 channel {ch} must be saturated: {} vs {expected}",
                plane[0]
            );
        }

        let mut q0 = vec![0.5f64; 64];
        let mut q1 = vec![0.5f64; 64];
        let mut q2 = vec![0.5f64; 64];
        let mut q3 = vec![0.5f64; 64];
        let mut refs64: [&mut [f64]; 4] = [&mut q0, &mut q1, &mut q2, &mut q3];
        node.process_block_f64(&mut refs64);
        for (ch, plane) in [&q0, &q1, &q2, &q3].iter().enumerate() {
            assert!(
                (plane[0] - expected as f64).abs() < 1e-6,
                "f64 channel {ch} must be saturated: {} vs {expected}",
                plane[0]
            );
        }
    }

    /// A sample-rate change rebuilds the processors; the stored settings
    /// must be reapplied rather than silently reset to defaults.
    #[test]
    fn prepare_reapplies_the_stored_config() {
        let mut node = saturating_node();
        <FxNode as DspNode>::prepare(&mut node, 96_000.0, 2);
        assert!(node.distortion_enabled, "distortion must survive prepare()");
        assert_eq!(node.saturator.drive, 2.0);
        assert_eq!(node.saturator.wet, 1.0);
    }
}
