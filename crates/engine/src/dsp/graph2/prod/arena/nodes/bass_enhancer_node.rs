use crate::dsp::{
    bass_enhancer::BassEnhancer,
    graph2::prod::arena::node::DspNode,
    pipeline::{DspStageCapability, StageChannelSupport, StagePrecision},
};

/// Psychoacoustic bass-enhancer node.
///
/// The DSP body is the engine's one [`BassEnhancer`] implementation, shared
/// with the reference pipeline — this node only describes it to the arena and
/// forwards the front pair, exactly like [`super::StereoNode`] does for the
/// stereo enhancer.
pub struct BassEnhancerNode {
    pub enhancer: BassEnhancer,
}

impl Default for BassEnhancerNode {
    fn default() -> Self {
        Self::new(44_100.0)
    }
}

impl BassEnhancerNode {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            enhancer: BassEnhancer::new(sample_rate),
        }
    }
}

impl DspNode for BassEnhancerNode {
    fn capability(&self) -> DspStageCapability {
        DspStageCapability {
            name: "bass_enhancer",
            channel_support: StageChannelSupport::StereoOnly,
            position: "post-mix",
            stateful: true,
            realtime_safe: true,
            bit_perfect_compatible: false,
            sample_rate_sensitive: true,
            precision: StagePrecision::Any,
        }
    }

    fn is_active(&self) -> bool {
        self.enhancer.is_enabled()
    }

    fn reset(&mut self) {
        self.enhancer.reset();
    }

    fn prepare(&mut self, sample_rate: f32, _max_channels: usize) {
        self.enhancer.set_sample_rate(sample_rate);
    }

    fn process_block_f32(&mut self, planes: &mut [&mut [f32]]) {
        if planes.len() < 2 {
            return;
        }
        let (front, rest) = planes.split_at_mut(1);
        self.enhancer.process_block(front[0], rest[0]);
    }

    fn process_block_f64(&mut self, planes: &mut [&mut [f64]]) {
        if planes.len() < 2 {
            return;
        }
        let (front, rest) = planes.split_at_mut(1);
        self.enhancer.process_block_f64(front[0], rest[0]);
    }
}
