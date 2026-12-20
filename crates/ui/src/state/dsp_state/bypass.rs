//! Keep temporary bypass changes out of the persistent listening profile.
use super::*;
use crate::components::eq_panel::PersistentEqState;

impl DspState {
    pub(crate) fn awaiting_bypass(&self) -> bool {
        self.pending_bypass.is_some()
    }

    pub(crate) fn resolve_bypass(&mut self, session: &AudioSession, accepted: bool) {
        let Some(request) = self.pending_bypass.take() else {
            return;
        };
        if !accepted {
            return;
        }
        match request {
            BypassRequest::Temporary => self.enter_pure_direct(session),
            BypassRequest::Persistent => {
                self.settings_tab.bit_perfect = true;
                session.set_bit_perfect(true);
            }
        }
    }

    pub(super) fn disable_bypass(session: &AudioSession, volume: f32) {
        // Read the path before disabling bypass clears the engine's report.
        let hardware = matches!(
            session.playback_info().volume_path,
            Some(audio_session::engine::dsp::pipeline::VolumePath::Hardware)
        );
        session.set_bit_perfect(false);
        if !hardware {
            session.set_volume(volume);
        }
    }

    pub(crate) fn persisted_chain(&self) -> (PersistentEqState, SettingsTabState) {
        let mut eq = PersistentEqState::from(&self.eq_panel);
        let mut dsp = self.settings_tab.clone();
        if let Some(saved) = self.pure_direct_saved {
            eq.eq_enabled = saved.eq_enabled;
            eq.eq_mode = Some(saved.eq_mode);
            eq.graphic_enabled =
                saved.eq_enabled && saved.eq_mode == audio_session::engine::config::EqMode::Graphic;
            eq.preamp_db = saved.preamp_db;
            eq.graphic_preamp_db = saved.preamp_db;
            eq.limiter_enabled = saved.limiter_enabled;
            eq.compressor_enabled = saved.compressor_enabled;
            dsp.speed = saved.speed;
            dsp.spatial_enabled = saved.spatial_enabled;
            dsp.stereo_enhancer_enabled = saved.stereo_enhancer_enabled;
            dsp.bit_perfect = saved.previous_request;
        }
        (eq, dsp)
    }
}
