//! Serialisable snapshot of the EQ studio for app persistence.

use super::{
    CrossfeedViewMode, CustomEqPreset, EqPanelState, EqPreset, EqTab, EqViewMode, ParametricBand,
};
use audio_session::engine::config::{CrossfeedProfile, EqMode, GraphicEqLayout};
use audio_session::engine::dsp::limiter::LimiterMode;
use serde::{Deserialize, Serialize};

/// The version of the persisted EQ snapshot's *meaning*.
///
/// Bumped when a stored field's semantics change, so [`PersistentEqState::apply_to`]
/// can migrate the blobs written by an older build. Version 1 reverses the
/// default of `auto_headroom`; version 2 re-arms the output limiter that
/// older builds defaulted off; version 3 adds the psychoacoustic bass
/// enhancer; version 4 adds tunable independent Tone settings and upgrades
/// untouched `Transparent / -1.0 dBFS` factory limiter settings to `BassSafe / -0.1 dBFS`.
/// Version 6 adds opt-in output-level matching for automatic EQ headroom.
const SCHEMA_VERSION: u32 = 6;

fn default_tone_enabled() -> bool {
    true
}
fn default_bass_freq_hz() -> f32 {
    100.0
}
fn default_bass_q() -> f32 {
    1.1
}
fn default_treble_freq_hz() -> f32 {
    10_000.0
}
fn default_treble_q() -> f32 {
    std::f32::consts::FRAC_1_SQRT_2
}

/// Serde-serializable snapshot of EQ panel settings for persistent storage across sessions
///
/// `#[serde(default)]` at the struct level means a field added in a later build
/// reads back as the fresh panel's value rather than failing the whole parse —
/// which would silently discard every EQ setting the user had.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistentEqState {
    /// `0` for blobs written before this field existed.
    ///
    /// The field-level `default` is load-bearing. The container's
    /// `#[serde(default)]` fills a missing field from `Default::default()`,
    /// which is a *fresh* snapshot and therefore reports the current version —
    /// every legacy blob would then look already migrated and keep the old
    /// `auto_headroom` default forever. A missing version must read as 0.
    #[serde(default)]
    pub schema_version: u32,
    pub is_open: bool,
    pub window_pos: Option<[f32; 2]>,
    /// The last size the user dragged the studio to. `None` means the default.
    pub window_size: Option<[f32; 2]>,
    #[serde(default)]
    pub view_mode: EqViewMode,
    pub active_tab: EqTab,
    pub eq_enabled: bool,
    /// `None` in state written before the mode existed; `apply_to` infers it
    /// from the legacy `graphic_enabled` flag rather than resetting the user
    /// to parametric bands they never chose. The field-level default matters:
    /// the container default is a fresh panel, whose mode is already Graphic.
    #[serde(default)]
    pub eq_mode: Option<EqMode>,
    pub graphic_enabled: bool,
    pub graphic_layout: GraphicEqLayout,
    pub graphic_gains: Vec<f32>,
    pub graphic_preamp_db: f32,
    pub selected_preset: EqPreset,
    pub custom_presets: Vec<CustomEqPreset>,
    pub selected_custom_preset_idx: Option<usize>,
    pub extended_range: bool,
    pub preamp_db: f32,
    pub auto_headroom: bool,
    /// Restore auto-headroom reservations at output level.
    pub match_output_level: bool,
    /// Parametric bands — AutoEQ targets can write up to 64, so the complete
    /// bank must survive a restart and a chain-preset round trip.
    pub bands: Vec<ParametricBand>,
    #[serde(default = "default_tone_enabled")]
    pub tone_enabled: bool,
    pub bass_shelf_db: f32,
    #[serde(default = "default_bass_freq_hz")]
    pub bass_freq_hz: f32,
    #[serde(default = "default_bass_q")]
    pub bass_q: f32,
    pub treble_shelf_db: f32,
    #[serde(default = "default_treble_freq_hz")]
    pub treble_freq_hz: f32,
    #[serde(default = "default_treble_q")]
    pub treble_q: f32,
    pub midside_eq: bool,
    pub stereo_width: f32,
    pub balance: f32,
    /// Psychoacoustic bass enhancer. Added in v3; a v2 blob reads back as
    /// disabled with factory parameters.
    pub bass_enhancer_enabled: bool,
    pub bass_enhancer_crossover_hz: f32,
    pub bass_enhancer_subsonic_cut_hz: f32,
    pub bass_enhancer_drive: f32,
    pub bass_enhancer_harmonics_mix: f32,
    pub bass_enhancer_direct_sub_mix: f32,
    pub dither_enabled: bool,
    pub limiter_enabled: bool,
    pub limiter_mode: LimiterMode,
    pub limiter_true_peak: bool,
    pub limiter_lookahead_ms: f32,
    pub limiter_attack_ms: f32,
    pub limiter_release_ms: f32,
    pub limiter_ceiling_db: f32,
    pub limiter_soft_clip: bool,
    pub compressor_enabled: bool,
    pub comp_threshold: [f32; 3],
    pub comp_ratio: [f32; 3],
    pub comp_attack_ms: [f32; 3],
    pub comp_release_ms: [f32; 3],
    pub comp_makeup_db: [f32; 3],
    pub comp_knee_db: [f32; 3],
    pub comp_stereo_link: [bool; 3],
    pub crossfeed_enabled: bool,
    pub crossfeed_profile: CrossfeedProfile,
    pub crossfeed_freq: f32,
    pub crossfeed_q: f32,
    pub crossfeed_delay_ms: f32,
    #[serde(default)]
    pub crossfeed_view_mode: CrossfeedViewMode,
    pub correction_enabled: bool,
    pub correction_depth: f32,
    pub correction_ir_path: String,
    /// The creative-effects settings.
    #[serde(default)]
    pub fx: audio_session::engine::config::FxConfig,
}

impl From<&EqPanelState> for PersistentEqState {
    fn from(s: &EqPanelState) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            is_open: s.is_open,
            window_pos: s.window_pos,
            window_size: s.window_size,
            view_mode: s.view_mode,
            active_tab: s.active_tab,
            eq_enabled: s.eq_enabled,
            eq_mode: Some(s.eq_mode),
            graphic_enabled: s.graphic_enabled,
            graphic_layout: s.graphic_layout.clone(),
            graphic_gains: s.graphic_gains.to_vec(),
            graphic_preamp_db: s.graphic_preamp_db,
            selected_preset: s.selected_preset,
            custom_presets: s.custom_presets.clone(),
            selected_custom_preset_idx: s.selected_custom_preset_idx,
            extended_range: s.extended_range,
            preamp_db: s.preamp_db,
            auto_headroom: s.auto_headroom,
            match_output_level: s.match_output_level,
            bands: s.bands.clone(),
            tone_enabled: s.tone_enabled,
            bass_shelf_db: s.bass_shelf_db,
            bass_freq_hz: s.bass_freq_hz,
            bass_q: s.bass_q,
            treble_shelf_db: s.treble_shelf_db,
            treble_freq_hz: s.treble_freq_hz,
            treble_q: s.treble_q,
            midside_eq: s.midside_eq,
            stereo_width: s.stereo_width,
            balance: s.balance,
            bass_enhancer_enabled: s.bass_enhancer_enabled,
            bass_enhancer_crossover_hz: s.bass_enhancer_crossover_hz,
            bass_enhancer_subsonic_cut_hz: s.bass_enhancer_subsonic_cut_hz,
            bass_enhancer_drive: s.bass_enhancer_drive,
            bass_enhancer_harmonics_mix: s.bass_enhancer_harmonics_mix,
            bass_enhancer_direct_sub_mix: s.bass_enhancer_direct_sub_mix,
            dither_enabled: s.dither_enabled,
            limiter_enabled: s.limiter_enabled,
            limiter_mode: s.limiter_mode,
            limiter_true_peak: s.limiter_true_peak,
            limiter_lookahead_ms: s.limiter_lookahead_ms,
            limiter_attack_ms: s.limiter_attack_ms,
            limiter_release_ms: s.limiter_release_ms,
            limiter_ceiling_db: s.limiter_ceiling_db,
            limiter_soft_clip: s.limiter_soft_clip,
            compressor_enabled: s.compressor_enabled,
            comp_threshold: s.comp_threshold,
            comp_ratio: s.comp_ratio,
            comp_attack_ms: s.comp_attack_ms,
            comp_release_ms: s.comp_release_ms,
            comp_makeup_db: s.comp_makeup_db,
            comp_knee_db: s.comp_knee_db,
            comp_stereo_link: s.comp_stereo_link,
            crossfeed_enabled: s.crossfeed_enabled,
            crossfeed_profile: s.crossfeed_profile,
            crossfeed_freq: s.crossfeed_freq,
            crossfeed_q: s.crossfeed_q,
            crossfeed_delay_ms: s.crossfeed_delay_ms,
            crossfeed_view_mode: s.crossfeed_view_mode,
            correction_enabled: s.correction_enabled,
            correction_depth: s.correction_depth,
            correction_ir_path: s.correction_ir_path.clone(),
            fx: s.fx,
        }
    }
}

impl Default for PersistentEqState {
    fn default() -> Self {
        Self::from(&EqPanelState::default())
    }
}

impl PersistentEqState {
    pub fn apply_to(&self, state: &mut EqPanelState) {
        state.is_open = self.is_open;
        state.window_pos = self
            .window_pos
            .filter(|[x, y]| x.is_finite() && y.is_finite());
        state.window_size = self
            .window_size
            .filter(|[w, h]| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0);
        state.view_mode = self.view_mode;
        state.active_tab = self.active_tab;
        // Before the explicit mode existed the header master was the OR of
        // the two layer flags. A persisted graphic layer that was on is
        // therefore audible state even if the parametric flag was off.
        let legacy_graphic = self.eq_mode.is_none() && self.graphic_enabled;
        state.eq_enabled = self.eq_enabled || legacy_graphic;
        state.eq_mode = self.eq_mode.unwrap_or(if self.graphic_enabled {
            EqMode::Graphic
        } else {
            EqMode::Parametric
        });
        state.graphic_enabled = state.eq_enabled && state.eq_mode == EqMode::Graphic;
        // Graphic and Parametric are the two tabs that own a curve mode. A
        // snapshot written before the mode existed can pair the wrong tab with
        // the audible stage; reconcile it so the selected page always describes
        // what the engine is playing.
        match (state.active_tab, state.eq_mode) {
            (EqTab::Graphic, EqMode::Parametric) => state.active_tab = EqTab::Parametric,
            (EqTab::Parametric, EqMode::Graphic) => state.active_tab = EqTab::Graphic,
            _ => {}
        }
        state.graphic_layout = self.graphic_layout.clone();
        for (i, &g) in self.graphic_gains.iter().take(64).enumerate() {
            state.graphic_gains[i] = g;
        }
        state.selected_preset = self.selected_preset;
        state.custom_presets = self.custom_presets.clone();
        state.selected_custom_preset_idx = self.selected_custom_preset_idx;
        state.extended_range = self.extended_range;
        if state.needs_extended_range() {
            state.extended_range = true;
        }
        // Two persisted preamp fields grew from the old ownership split. The
        // mode tells us which one the user could hear; a nonzero value on the
        // inactive stage must not become the new shared preamp.
        let preamp = match state.eq_mode {
            EqMode::Graphic => self.graphic_preamp_db,
            EqMode::Parametric => self.preamp_db,
        };
        state.set_preamp(preamp);
        // Version 0 was written while `auto_headroom` defaulted to **on**. That
        // default is gone: it attenuates the whole mix by the curve's peak
        // boost, so every slider move keeps its *shape* but the level never
        // rises — a +6 dB bass slider ends up at 0 dB against a −6 dB mix. A
        // value persisted from that default is indistinguishable from a
        // deliberate choice, so it would stay on forever and the EQ would keep
        // sounding like it does nothing. Reset it once, on the migration.
        state.auto_headroom = self.schema_version >= 1 && self.auto_headroom;
        state.match_output_level = self.match_output_level;
        state.bands = self.bands.clone();
        state.tone_enabled = self.tone_enabled;
        state.bass_shelf_db = self.bass_shelf_db;
        state.bass_freq_hz = self.bass_freq_hz;
        state.bass_q = self.bass_q;
        state.treble_shelf_db = self.treble_shelf_db;
        state.treble_freq_hz = self.treble_freq_hz;
        state.treble_q = self.treble_q;
        // Mid/Side is not available: the engine feeds one shared curve to
        // mid and side, which is identical to L/R filtering. A snapshot that
        // stored the old toggle must not resurrect it — the engine would then
        // report a mode change (and drop the bit-perfect claim) for something
        // that does not alter the audio. The field stays in the struct so a
        // future dual-bank implementation can read it back.
        state.midside_eq = false;
        state.stereo_width = self.stereo_width;
        state.balance = self.balance;
        state.bass_enhancer_enabled = self.bass_enhancer_enabled;
        state.bass_enhancer_crossover_hz = self.bass_enhancer_crossover_hz;
        state.bass_enhancer_subsonic_cut_hz = self.bass_enhancer_subsonic_cut_hz;
        state.bass_enhancer_drive = self.bass_enhancer_drive;
        state.bass_enhancer_harmonics_mix = self.bass_enhancer_harmonics_mix;
        state.bass_enhancer_direct_sub_mix = self.bass_enhancer_direct_sub_mix;
        state.dither_enabled = self.dither_enabled;
        state.limiter_enabled = self.limiter_enabled;
        state.limiter_mode = self.limiter_mode;
        state.limiter_true_peak = self.limiter_true_peak;
        state.limiter_lookahead_ms = self.limiter_lookahead_ms;
        state.limiter_attack_ms = self.limiter_attack_ms;
        state.limiter_release_ms = self.limiter_release_ms;
        state.limiter_ceiling_db = self.limiter_ceiling_db;
        state.limiter_soft_clip = self.limiter_soft_clip;
        // Version 2: the output limiter was introduced in builds that
        // defaulted it **off**, so a v0/v1 blob records `false` whether the
        // user chose that or merely inherited the default. A disabled limiter
        // is what turned a boosted EQ into hard-clipped distortion at the
        // output, so it is re-armed once on migration — the same shape as the
        // v1 auto-headroom reset. A v2 snapshot's `false` is a real choice and
        // survives untouched.
        if self.schema_version < 2 {
            state.limiter_enabled = true;
            state.limiter_true_peak = true;
        }
        // Version 4/5: upgrade pre-v5 `Transparent` limiter defaults to `BassSafe`
        // (Dynamic Bass) once so existing profiles with custom ceilings like
        // `-0.1 dBFS` also get split-band bass protection; explicit post-v5
        // choices survive untouched.
        if self.schema_version < 5 && state.limiter_mode == LimiterMode::Transparent {
            state.limiter_mode = LimiterMode::BassSafe;
            if (state.limiter_ceiling_db - (-1.0)).abs() < 0.01 {
                state.limiter_ceiling_db = -0.1;
            }
        }
        state.compressor_enabled = self.compressor_enabled;
        state.comp_threshold = self.comp_threshold;
        state.comp_ratio = self.comp_ratio;
        state.comp_attack_ms = self.comp_attack_ms;
        state.comp_release_ms = self.comp_release_ms;
        state.comp_makeup_db = self.comp_makeup_db;
        state.comp_knee_db = self.comp_knee_db;
        state.comp_stereo_link = self.comp_stereo_link;
        state.crossfeed_enabled = self.crossfeed_enabled;
        state.crossfeed_profile = self.crossfeed_profile;
        state.crossfeed_freq = self.crossfeed_freq;
        state.crossfeed_q = self.crossfeed_q;
        state.crossfeed_delay_ms = self.crossfeed_delay_ms;
        state.crossfeed_view_mode = self.crossfeed_view_mode;
        state.correction_enabled = self.correction_enabled;
        state.correction_depth = self.correction_depth;
        state.correction_ir_path = self.correction_ir_path.clone();
        state.fx = self.fx;
    }
}
