//! Named, persistent snapshots of the entire DSP chain.
//!
//! The EQ panel can already save a *curve* (`CustomEqPreset`), but an audiophile
//! setup is rarely just a curve: a headphone correction profile is a parametric
//! curve plus a crossfeed setting plus a preamp, and a speaker setup is a
//! crossover plus LFE trim plus an up/down-mix choice. Rebuilding that by hand
//! on every switch is the reason people keep notes.
//!
//! A [`ChainPreset`] captures the whole signal path in one named object:
//!
//! - Equalizer: parametric bands, graphic sliders, preamp, auto headroom
//! - Tone: bass/treble shelves, stereo width, balance
//! - Dynamics: limiter and multiband compressor
//! - Creative effects: chorus, flanger, phaser, delay and distortion
//! - Filters: crossfeed, room/headphone correction
//! - Mix bus: bass management crossover, LFE, up/down mixing
//!
//! It deliberately does **not** capture device selection, resampler policy or
//! spatial rendering: those describe the hardware and the room, not the chain,
//! and swapping them mid-track would restart the output device.
//!
//! Applying a preset only writes into the two state structs; the caller pushes
//! the result to the audio session with `DspState::sync_chain_to_session`.

use audio_session::engine::config::{BassManagementConfig, ChannelMixConfig, LfeConfig};
use serde::{Deserialize, Serialize};

use crate::components::eq_panel::EqPanelState;
use crate::components::settings_tab::SettingsTabState;
pub(super) fn copy_f32s(dst: &mut [f32], src: &[f32]) {
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        *d = *s;
    }
}

pub(super) fn copy_bools(dst: &mut [bool], src: &[bool]) {
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        *d = *s;
    }
}

mod eq;

pub use eq::ChainEq;

/// One named snapshot of the whole DSP chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChainPreset {
    pub name: String,
    /// Optional free-form note, e.g. which headphones it was measured for.
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub eq: ChainEq,
    #[serde(default)]
    pub bass_management: BassManagementConfig,
    #[serde(default)]
    pub lfe: LfeConfig,
    #[serde(default)]
    pub channel_mix: ChannelMixConfig,
}

impl ChainPreset {
    /// Capture the current chain under a name.
    pub fn capture(
        name: impl Into<String>,
        note: impl Into<String>,
        eq_panel: &EqPanelState,
        settings: &SettingsTabState,
    ) -> Self {
        Self {
            name: name.into(),
            note: note.into(),
            eq: ChainEq::capture(eq_panel),
            bass_management: settings.bass_management.clone(),
            lfe: settings.lfe.clone(),
            channel_mix: settings.channel_mix.clone(),
        }
    }

    /// Write this preset into the live EQ panel and settings state.
    pub fn apply(&self, eq_panel: &mut EqPanelState, settings: &mut SettingsTabState) {
        self.eq.apply_to(eq_panel);
        settings.bass_management = self.bass_management.clone();
        settings.lfe = self.lfe.clone();
        settings.channel_mix = self.channel_mix.clone();
    }

    /// One-line description for the preset list.
    pub fn summary(&self) -> String {
        let mut parts = vec![self.eq.summary()];
        if self.bass_management.enabled {
            parts.push(format!("sub {:.0}Hz", self.bass_management.crossover_hz));
        }
        if self.lfe.enabled {
            parts.push("LFE".to_string());
        }
        if self.channel_mix.enabled {
            parts.push("remix".to_string());
        }
        parts.join(" · ")
    }
}

/// Insert or replace a preset by name, returning its index.
///
/// Names are the user-facing identity, so saving the same name twice
/// overwrites rather than accumulating near-duplicates.
pub fn upsert(presets: &mut Vec<ChainPreset>, preset: ChainPreset) -> usize {
    if let Some(idx) = presets
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(&preset.name))
    {
        presets[idx] = preset;
        idx
    } else {
        presets.push(preset);
        presets.len() - 1
    }
}

#[cfg(test)]
mod tests;
