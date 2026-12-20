//! The equalizer side of a chain preset: capture from, and apply to, the
//! EQ panel state.

use super::{copy_bools, copy_f32s};
use audio_session::engine::config::{CrossfeedProfile, EqMode, GraphicEqLayout};
use audio_session::engine::dsp::limiter::LimiterMode;
use serde::{Deserialize, Serialize};

use crate::components::eq_panel::{EqPanelState, ParametricBand};

fn default_chain_tone_enabled() -> bool {
    true
}
fn default_chain_bass_freq() -> f32 {
    100.0
}
fn default_chain_bass_q() -> f32 {
    1.1
}
fn default_chain_treble_freq() -> f32 {
    10_000.0
}
fn default_chain_treble_q() -> f32 {
    std::f32::consts::FRAC_1_SQRT_2
}

/// The equalizer side of the chain: everything the EQ panel owns that changes
/// the signal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChainEq {
    // ── Equalizer ────────────────────────────────────────────────
    pub eq_enabled: bool,
    /// `None` for chain presets saved before the explicit mode existed; apply
    /// infers it from the legacy `graphic_enabled` flag. The field-level
    /// default is required because the container default is a fresh panel,
    /// whose explicit mode would otherwise erase the legacy signal.
    #[serde(default)]
    pub eq_mode: Option<EqMode>,
    pub bands: Vec<ParametricBand>,
    pub preamp_db: f32,
    pub auto_headroom: bool,
    pub match_output_level: bool,
    pub graphic_enabled: bool,
    pub graphic_layout: GraphicEqLayout,
    pub graphic_gains: Vec<f32>,
    pub graphic_preamp_db: f32,

    // ── Tone ─────────────────────────────────────────────────────
    #[serde(default = "default_chain_tone_enabled")]
    pub tone_enabled: bool,
    pub bass_shelf_db: f32,
    #[serde(default = "default_chain_bass_freq")]
    pub bass_freq_hz: f32,
    #[serde(default = "default_chain_bass_q")]
    pub bass_q: f32,
    pub treble_shelf_db: f32,
    #[serde(default = "default_chain_treble_freq")]
    pub treble_freq_hz: f32,
    #[serde(default = "default_chain_treble_q")]
    pub treble_q: f32,
    pub stereo_width: f32,
    pub balance: f32,
    pub dither_enabled: bool,

    // ── Dynamics ─────────────────────────────────────────────────
    pub limiter_enabled: bool,
    pub limiter_mode: LimiterMode,
    pub limiter_true_peak: bool,
    pub limiter_lookahead_ms: f32,
    pub limiter_attack_ms: f32,
    pub limiter_release_ms: f32,
    pub limiter_ceiling_db: f32,
    pub limiter_soft_clip: bool,

    pub compressor_enabled: bool,
    pub comp_threshold: Vec<f32>,
    pub comp_ratio: Vec<f32>,
    pub comp_attack_ms: Vec<f32>,
    pub comp_release_ms: Vec<f32>,
    pub comp_makeup_db: Vec<f32>,
    pub comp_knee_db: Vec<f32>,
    pub comp_stereo_link: Vec<bool>,

    // ── Filters & correction ─────────────────────────────────────
    pub crossfeed_enabled: bool,
    pub crossfeed_profile: CrossfeedProfile,
    pub crossfeed_freq: f32,
    pub crossfeed_q: f32,
    pub crossfeed_delay_ms: f32,

    pub correction_enabled: bool,
    pub correction_depth: f32,
    pub correction_ir_path: String,
    /// Older chains did not save the insert. Start them with all effects off.
    #[serde(default)]
    pub fx: audio_session::engine::config::FxConfig,
}

impl Default for ChainEq {
    /// A chain preset with no fields present deserialises to the panel's own
    /// defaults, so an older or partial preset never invents odd values.
    fn default() -> Self {
        Self::capture(&EqPanelState::default())
    }
}

impl ChainEq {
    /// Snapshot the signal-affecting state of the EQ panel.
    pub fn capture(panel: &EqPanelState) -> Self {
        Self {
            eq_enabled: panel.eq_enabled,
            eq_mode: Some(panel.eq_mode),
            bands: panel.bands.to_vec(),
            preamp_db: panel.preamp_db,
            auto_headroom: panel.auto_headroom,
            match_output_level: panel.match_output_level,
            graphic_enabled: panel.graphic_enabled,
            graphic_layout: panel.graphic_layout.clone(),
            graphic_gains: panel.graphic_gains.to_vec(),
            // One preamp authority. The legacy mirror is written from the
            // shared field, never the other way around.
            graphic_preamp_db: panel.preamp_db,

            tone_enabled: panel.tone_enabled,
            bass_shelf_db: panel.bass_shelf_db,
            bass_freq_hz: panel.bass_freq_hz,
            bass_q: panel.bass_q,
            treble_shelf_db: panel.treble_shelf_db,
            treble_freq_hz: panel.treble_freq_hz,
            treble_q: panel.treble_q,
            stereo_width: panel.stereo_width,
            balance: panel.balance,
            dither_enabled: panel.dither_enabled,

            limiter_enabled: panel.limiter_enabled,
            limiter_mode: panel.limiter_mode,
            limiter_true_peak: panel.limiter_true_peak,
            limiter_lookahead_ms: panel.limiter_lookahead_ms,
            limiter_attack_ms: panel.limiter_attack_ms,
            limiter_release_ms: panel.limiter_release_ms,
            limiter_ceiling_db: panel.limiter_ceiling_db,
            limiter_soft_clip: panel.limiter_soft_clip,

            compressor_enabled: panel.compressor_enabled,
            comp_threshold: panel.comp_threshold.to_vec(),
            comp_ratio: panel.comp_ratio.to_vec(),
            comp_attack_ms: panel.comp_attack_ms.to_vec(),
            comp_release_ms: panel.comp_release_ms.to_vec(),
            comp_makeup_db: panel.comp_makeup_db.to_vec(),
            comp_knee_db: panel.comp_knee_db.to_vec(),
            comp_stereo_link: panel.comp_stereo_link.to_vec(),

            crossfeed_enabled: panel.crossfeed_enabled,
            crossfeed_profile: panel.crossfeed_profile,
            crossfeed_freq: panel.crossfeed_freq,
            crossfeed_q: panel.crossfeed_q,
            crossfeed_delay_ms: panel.crossfeed_delay_ms,

            correction_enabled: panel.correction_enabled,
            correction_depth: panel.correction_depth,
            correction_ir_path: panel.correction_ir_path.clone(),
            fx: panel.fx,
        }
    }

    /// Add a per-track ReplayGain correction to whichever preamp the active
    /// mode will consume. Both mirrors are shifted so switching modes later
    /// keeps the same track correction instead of losing it in the inactive
    /// field.
    pub fn add_track_gain(&mut self, gain_db: f32) {
        self.preamp_db += gain_db;
        self.graphic_preamp_db += gain_db;
    }

    /// Write this snapshot back into the EQ panel.
    ///
    /// The parametric bank is restored as a whole. A modern AutoEQ chain can
    /// carry far more bands than the old fixed ten-row panel allowed.
    pub fn apply_to(&self, panel: &mut EqPanelState) {
        let mode = self.eq_mode.unwrap_or(if self.graphic_enabled {
            EqMode::Graphic
        } else {
            EqMode::Parametric
        });
        // The old header master was the OR of the two layer flags. An old
        // preset that enabled graphic EQ was audible even when its parametric
        // flag was off; do not restore it silently disabled.
        let legacy_graphic = self.eq_mode.is_none() && self.graphic_enabled;
        panel.eq_enabled = self.eq_enabled || legacy_graphic;
        panel.set_eq_mode(mode);
        // A chain may carry a 64-band AutoEQ correction; copying only the ten
        // rows the old panel exposed silently discarded most of the curve.
        panel.bands = self.bands.clone();
        // The two legacy preamp fields belonged to different stages: the
        // graphic value was audible when the graphic layer was on, and the
        // shared value when parametric EQ was. In the unified chain the mode
        // decides which one migrated; a nonzero value on the inactive stage
        // must not hijack the track.
        let preamp = match mode {
            EqMode::Graphic => self.graphic_preamp_db,
            EqMode::Parametric => self.preamp_db,
        };
        panel.set_preamp(preamp);
        panel.auto_headroom = self.auto_headroom;
        panel.match_output_level = self.match_output_level;
        panel.reset_curve_history();
        panel.graphic_layout = self.graphic_layout.clone();
        copy_f32s(&mut panel.graphic_gains, &self.graphic_gains);
        // Extended range is a display preference, not part of the chain diff.
        // A preset with a +18 dB band would otherwise be drawn on a ±12 dB
        // canvas while the engine still applied the full boost.
        if panel.needs_extended_range() {
            panel.extended_range = true;
        }

        panel.tone_enabled = self.tone_enabled;
        panel.bass_shelf_db = self.bass_shelf_db;
        panel.bass_freq_hz = self.bass_freq_hz;
        panel.bass_q = self.bass_q;
        panel.treble_shelf_db = self.treble_shelf_db;
        panel.treble_freq_hz = self.treble_freq_hz;
        panel.treble_q = self.treble_q;
        panel.stereo_width = self.stereo_width;
        panel.balance = self.balance;
        panel.dither_enabled = self.dither_enabled;

        panel.limiter_enabled = self.limiter_enabled;
        panel.limiter_mode = self.limiter_mode;
        panel.limiter_true_peak = self.limiter_true_peak;
        panel.limiter_lookahead_ms = self.limiter_lookahead_ms;
        panel.limiter_attack_ms = self.limiter_attack_ms;
        panel.limiter_release_ms = self.limiter_release_ms;
        panel.limiter_ceiling_db = self.limiter_ceiling_db;
        panel.limiter_soft_clip = self.limiter_soft_clip;

        panel.compressor_enabled = self.compressor_enabled;
        copy_f32s(&mut panel.comp_threshold, &self.comp_threshold);
        copy_f32s(&mut panel.comp_ratio, &self.comp_ratio);
        copy_f32s(&mut panel.comp_attack_ms, &self.comp_attack_ms);
        copy_f32s(&mut panel.comp_release_ms, &self.comp_release_ms);
        copy_f32s(&mut panel.comp_makeup_db, &self.comp_makeup_db);
        copy_f32s(&mut panel.comp_knee_db, &self.comp_knee_db);
        copy_bools(&mut panel.comp_stereo_link, &self.comp_stereo_link);

        panel.crossfeed_enabled = self.crossfeed_enabled;
        panel.crossfeed_profile = self.crossfeed_profile;
        panel.crossfeed_freq = self.crossfeed_freq;
        panel.crossfeed_q = self.crossfeed_q;
        panel.crossfeed_delay_ms = self.crossfeed_delay_ms;

        panel.correction_enabled = self.correction_enabled;
        panel.correction_depth = self.correction_depth;
        panel.fx = self.fx;
        panel.correction_draft = None;
        panel.correction_ir_path = self.correction_ir_path.clone();
    }

    /// Short human-readable summary of what is engaged.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        // One curve is audible. The legacy flags overlapped, so a graphic
        // chain used to be summarised as "10 graphic · parametric EQ" even
        // though only one source was driving the stage.
        let mode = self.eq_mode.unwrap_or(if self.graphic_enabled {
            EqMode::Graphic
        } else {
            EqMode::Parametric
        });
        let legacy_graphic = self.eq_mode.is_none() && self.graphic_enabled;
        if self.eq_enabled || legacy_graphic {
            match mode {
                EqMode::Graphic => {
                    parts.push(format!("{} graphic", self.graphic_layout.num_bands()));
                }
                EqMode::Parametric => parts.push("parametric EQ".to_string()),
            }
        }
        if self.bass_shelf_db.abs() > 0.05 || self.treble_shelf_db.abs() > 0.05 {
            parts.push(format!(
                "tone {:+.1}/{:+}",
                self.bass_shelf_db, self.treble_shelf_db
            ));
        }
        if self.limiter_enabled {
            parts.push("limiter".to_string());
        }
        if self.compressor_enabled {
            parts.push("compressor".to_string());
        }
        if self.crossfeed_enabled {
            parts.push("crossfeed".to_string());
        }
        if self.correction_enabled {
            parts.push("correction".to_string());
        }
        if self.fx.any_enabled() {
            parts.push(tr!("Creative Effects"));
        }
        if parts.is_empty() {
            parts.push("flat".to_string());
        }
        parts.join(" · ")
    }
}
