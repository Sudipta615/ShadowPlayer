//! The floating DSP/EQ studio.
//!
//! The panel is split into focused modules:
//!
//! - [`presets`] — factory/user presets and gain interpolation.
//! - [`parametric`] — the parametric-band model used by AutoEQ and chains.
//! - [`curve`] — the interactive frequency-response canvas and spline math.
//! - [`graphic`] — the Graphic Equalizer tab.
//! - [`tone`] — the Tone & Acoustics tab.
//! - [`advanced`] — the Advanced tab and its setting cards.
//! - [`dynamics`] — the limiter and compressor tab.
//! - [`filters`] — crossfeed and correction controls.
//! - [`controls`] — shared footer, slider, and toggle primitives.
//! - [`actions`] — the typed action sink returned to the dispatcher.
//! - [`persistence`] — the serde snapshot used across launches.
//!
//! `mod.rs` owns the panel state and the window shell.

use audio_session::engine::config::{CrossfeedProfile, EqMode, GraphicEqLayout, ToneConfig};
use audio_session::engine::dsp::limiter::LimiterMode;
use serde::{Deserialize, Serialize};

mod actions;
mod advanced;
mod controls;
pub mod crossfeed;
mod curve;
mod dynamics;
mod filters;
mod graphic;
mod header;
mod parametric;
mod persistence;
mod preset_library;
mod presets;
mod quick_tune;
mod tone;

mod render;
pub use actions::{EqPanelActions, PresetBindRequest, PresetSaveRequest};
pub use crossfeed::{CalibratedCrossfeedPreset, CrossfeedViewMode};
pub use persistence::PersistentEqState;
pub use render::show_eq_panel;

pub use controls::custom_toggle_switch;
pub use parametric::ParametricBand;
pub use presets::{CustomEqPreset, EqPreset};

/// Studio Persona View: Quick Tune macro dashboard vs Studio Pro multi-stage mastering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EqViewMode {
    #[default]
    StudioPro,
    QuickTune,
}

/// Lightweight snapshot of state for instant A/B audition comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct EqSnapshot {
    pub graphic_gains: [f32; 64],
    pub graphic_layout: GraphicEqLayout,
    /// The parametric bank, so an A/B comparison works in Parametric mode too.
    /// Without it the slots differed only by state the parametric curve never
    /// reads, and the toggle produced no audible change at all.
    pub bands: Vec<ParametricBand>,
    pub preamp_db: f32,
    pub match_output_level: bool,
    pub bass_shelf_db: f32,
    pub treble_shelf_db: f32,
    pub stereo_width: f32,
    pub balance: f32,
    pub crossfeed_enabled: bool,
    pub limiter_enabled: bool,
    pub compressor_enabled: bool,
    pub eq_mode: EqMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EqTab {
    #[default]
    Graphic,
    Tone,
    Advanced,
    Parametric,
    Dynamics,
    Filters,
    /// The creative effects: chorus, flanger, phaser, delay and saturation.
    Effects,
}

pub struct EqPanelState {
    pub is_open: bool,
    /// Whether the studio was open last frame, so the keyboard focus can be
    /// moved into it exactly once, when it opens.
    pub was_open: bool,
    pub active_tab: EqTab,
    /// The graphic-EQ band the keyboard is currently editing. Not persisted:
    /// it describes focus, not a preference.
    pub keyboard_band: usize,
    pub show_more_menu: bool,
    pub selected_preset: EqPreset,
    pub custom_presets: Vec<CustomEqPreset>,
    pub selected_custom_preset_idx: Option<usize>,
    pub is_saving_preset: bool,
    pub new_preset_name: String,
    pub extended_range: bool, // Extended ±24 dB range toggle
    /// User-placed window origin, persisted across launches.
    pub window_pos: Option<[f32; 2]>,
    /// User-resized window size, persisted across launches. Without this a
    /// shrunk panel reopened at the default size and egui's content-driven
    /// auto-expansion made it look like the resize had been ignored.
    pub window_size: Option<[f32; 2]>,
    /// Active studio persona: Quick Tune acoustic dashboard vs Studio Pro mastering.
    pub view_mode: EqViewMode,
    /// Whether we are currently auditioning slot A (false) or comparison slot B (true).
    pub is_auditioning_b: bool,
    /// Stored state for comparison slot A.
    pub snapshot_a: Option<EqSnapshot>,
    /// Stored state for comparison slot B.
    pub snapshot_b: Option<EqSnapshot>,
    /// Curve undo history buffer.
    pub undo_stack: Vec<[f32; 64]>,
    /// Curve redo history buffer.
    pub redo_stack: Vec<[f32; 64]>,

    // Parametric (legacy / AutoEQ targets)
    /// The single master switch. The graphic and parametric layers are both
    /// kept, but only the layer named by [`Self::eq_mode`] is audible.
    pub eq_enabled: bool,
    /// Which curve owns the engine's EQ stage.
    pub eq_mode: EqMode,
    /// The active parametric curve. AutoEQ can write 64 bands here; the
    /// summary view edits/opens the curve as a whole rather than truncating it
    /// to a fixed row count.
    pub bands: Vec<ParametricBand>,
    pub preamp_db: f32,
    pub auto_headroom: bool,
    /// Restore auto-headroom reservations at output level; output protection
    /// still applies. Only active with `auto_headroom`.
    pub match_output_level: bool,
    /// The headroom the **engine** is applying right now, in dB (≤ 0), read
    /// from its settings snapshot each frame before the panel draws.
    ///
    /// With auto-headroom on this is the negated peak of the live curve, and
    /// it is a real attenuation of the whole mix. The panel must show it next
    /// to the preamp — a `0.0 dB` preamp plus a `−13.7 dB` headroom is a
    /// `−13.7 dB` mix, and hiding that is what made a working boost look like
    /// it did nothing. Not persisted: it is a measurement, not a setting.
    pub engine_headroom_db: f32,

    /// Durable, DB-backed presets. The legacy `custom_presets` above predate
    /// the library and remain graphic-only; new saves go here so a curve can
    /// carry provenance and a device binding.
    pub library: crate::state::PresetLibraryState,

    // Graphic (supports up to 64 bands)
    pub graphic_enabled: bool,
    pub graphic_layout: GraphicEqLayout,
    pub graphic_gains: [f32; 64],
    pub graphic_preamp_db: f32,

    // Tone & Acoustics
    pub tone_enabled: bool,
    pub bass_shelf_db: f32,
    pub bass_freq_hz: f32,
    pub bass_q: f32,
    pub treble_shelf_db: f32,
    pub treble_freq_hz: f32,
    pub treble_q: f32,
    pub midside_eq: bool,
    pub stereo_width: f32,
    pub balance: f32,
    /// Psychoacoustic bass enhancer (see `audio_session::engine`):
    /// fills the 80–140 Hz region with generated harmonics so small
    /// transducers reproduce sub-bass pitch without cone excursion. Opt-in;
    /// every control is inert while `bass_enhancer_enabled` is false.
    pub bass_enhancer_enabled: bool,
    /// Crossover: below this frequency, energy is treated as "sub" and fed
    /// to the harmonic generator. DSP range 40–200 Hz; factory 80 Hz.
    pub bass_enhancer_crossover_hz: f32,
    /// Subsonic rumble high-pass on the sub path. DSP range 15–50 Hz;
    /// factory 30 Hz.
    pub bass_enhancer_subsonic_cut_hz: f32,
    /// Harmonic drive / saturation amount. DSP range 0.1–8.0; factory 1.5.
    pub bass_enhancer_drive: f32,
    /// Level of generated harmonics added back. DSP range 0.0–2.0;
    /// factory 0.35.
    pub bass_enhancer_harmonics_mix: f32,
    /// Original sub-bass passthrough level. DSP range 0.0–1.0; factory 1.0.
    pub bass_enhancer_direct_sub_mix: f32,
    pub dither_enabled: bool,

    // Dynamics (Limiter & Compressor)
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
    /// Which compressor band the Dynamics tab is editing. Scratch state.
    pub comp_band: usize,

    // Filters & Correction
    pub crossfeed_enabled: bool,
    pub crossfeed_profile: CrossfeedProfile,
    pub crossfeed_freq: f32,
    pub crossfeed_q: f32,
    pub crossfeed_delay_ms: f32,
    pub crossfeed_view_mode: CrossfeedViewMode,

    pub correction_enabled: bool,
    pub correction_depth: f32,
    pub correction_ir_path: String,

    // Creative effects (chorus, flanger, phaser, delay, saturation).
    //
    /// One struct, not five: the engine's insert is configured in one go, so
    /// the panel cannot describe a state the engine cannot run.
    pub fx: audio_session::engine::config::FxConfig,
}

impl Default for EqPanelState {
    fn default() -> Self {
        Self {
            is_open: false,
            was_open: false,
            active_tab: EqTab::Graphic,
            keyboard_band: 0,
            show_more_menu: false,
            selected_preset: EqPreset::Flat,
            custom_presets: Vec::new(),
            selected_custom_preset_idx: None,
            is_saving_preset: false,
            new_preset_name: String::new(),
            extended_range: false,

            eq_enabled: false,
            eq_mode: EqMode::Graphic,
            bands: ParametricBand::default_ladder(),
            preamp_db: 0.0,
            // Static auto-headroom is opt-in. It lowers the *whole* signal by
            // the curve's peak boost, so enabling it silently turns a +6 dB
            // bass slider into 0 dB at the centre and −6 dB everywhere else.
            auto_headroom: false,
            match_output_level: false,
            engine_headroom_db: 0.0,
            library: crate::state::PresetLibraryState::default(),

            graphic_enabled: false,
            graphic_layout: GraphicEqLayout::TenBand,
            graphic_gains: [0.0; 64],
            graphic_preamp_db: 0.0,

            tone_enabled: true,
            bass_shelf_db: 0.0,
            bass_freq_hz: 100.0,
            bass_q: 1.1,
            treble_shelf_db: 0.0,
            treble_freq_hz: 10_000.0,
            treble_q: std::f32::consts::FRAC_1_SQRT_2,
            midside_eq: false,
            stereo_width: 1.0,
            balance: 0.0,
            bass_enhancer_enabled: false,
            bass_enhancer_crossover_hz: 80.0,
            bass_enhancer_subsonic_cut_hz: 30.0,
            bass_enhancer_drive: 1.5,
            bass_enhancer_harmonics_mix: 0.35,
            bass_enhancer_direct_sub_mix: 1.0,
            dither_enabled: false,

            // The output guard is on by default in Dynamic Bass (BassSafe)
            // mode so boosted bass punches clean without ducking vocals.
            limiter_enabled: true,
            limiter_mode: LimiterMode::BassSafe,
            limiter_true_peak: true,
            limiter_lookahead_ms: 5.0,
            limiter_attack_ms: 0.3,
            limiter_release_ms: 100.0,
            limiter_ceiling_db: -0.1,
            limiter_soft_clip: false,

            compressor_enabled: false,
            comp_threshold: [-24.0, -18.0, -18.0],
            comp_ratio: [4.0, 3.0, 3.0],
            comp_attack_ms: [10.0, 10.0, 5.0],
            comp_release_ms: [100.0, 100.0, 80.0],
            comp_makeup_db: [0.0; 3],
            comp_knee_db: [3.0; 3],
            comp_stereo_link: [true; 3],
            comp_band: 0,

            crossfeed_enabled: false,
            crossfeed_profile: CrossfeedProfile::Bauer,
            crossfeed_freq: 700.0,
            crossfeed_q: 0.707,
            crossfeed_delay_ms: 0.3,
            crossfeed_view_mode: CrossfeedViewMode::default(),

            correction_enabled: false,
            correction_depth: 1.0,
            correction_ir_path: String::new(),
            fx: audio_session::engine::config::FxConfig::default(),
            window_pos: None,
            window_size: None,
            view_mode: EqViewMode::StudioPro,
            is_auditioning_b: false,
            snapshot_a: None,
            snapshot_b: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl EqPanelState {
    /// The psychoacoustic bass enhancer's complete configuration, in one
    /// atomic snapshot for the engine.
    pub fn bass_enhancer_config(&self) -> audio_session::engine::config::BassEnhancerConfig {
        audio_session::engine::config::BassEnhancerConfig {
            enabled: self.bass_enhancer_enabled,
            crossover_hz: self.bass_enhancer_crossover_hz,
            subsonic_cut_hz: self.bass_enhancer_subsonic_cut_hz,
            drive: self.bass_enhancer_drive,
            harmonics_mix: self.bass_enhancer_harmonics_mix,
            direct_sub_mix: self.bass_enhancer_direct_sub_mix,
        }
    }

    /// Capture current audible settings as an `EqSnapshot` for comparison.
    pub fn current_snapshot(&self) -> EqSnapshot {
        EqSnapshot {
            graphic_gains: self.graphic_gains,
            graphic_layout: self.graphic_layout.clone(),
            bands: self.bands.clone(),
            preamp_db: self.preamp_db,
            match_output_level: self.match_output_level,
            bass_shelf_db: self.bass_shelf_db,
            treble_shelf_db: self.treble_shelf_db,
            stereo_width: self.stereo_width,
            balance: self.balance,
            crossfeed_enabled: self.crossfeed_enabled,
            limiter_enabled: self.limiter_enabled,
            compressor_enabled: self.compressor_enabled,
            eq_mode: self.eq_mode,
        }
    }

    /// Restore settings from an `EqSnapshot`.
    pub fn apply_snapshot(&mut self, snap: &EqSnapshot) {
        self.graphic_gains = snap.graphic_gains;
        self.graphic_layout = snap.graphic_layout.clone();
        self.bands = snap.bands.clone();
        self.preamp_db = snap.preamp_db;
        self.graphic_preamp_db = snap.preamp_db;
        self.match_output_level = snap.match_output_level;
        self.bass_shelf_db = snap.bass_shelf_db;
        self.treble_shelf_db = snap.treble_shelf_db;
        self.stereo_width = snap.stereo_width;
        self.balance = snap.balance;
        self.crossfeed_enabled = snap.crossfeed_enabled;
        self.limiter_enabled = snap.limiter_enabled;
        self.compressor_enabled = snap.compressor_enabled;
        self.eq_mode = snap.eq_mode;
    }

    /// Record a curve checkpoint for undo.
    pub fn push_undo(&mut self) {
        if self.undo_stack.last() != Some(&self.graphic_gains) {
            self.undo_stack.push(self.graphic_gains);
            if self.undo_stack.len() > 25 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
    }

    /// Undo last curve tweak.
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.graphic_gains);
            self.graphic_gains = prev;
            true
        } else {
            false
        }
    }

    /// Redo curve tweak.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.graphic_gains);
            self.graphic_gains = next;
            true
        } else {
            false
        }
    }

    /// Toggle between A/B audition slots.
    ///
    /// The caller must push every restored stage to the engine (the header
    /// does): applying the snapshot only updates the panel's model, and the
    /// old code dispatched the graphic curve alone, so tone, width, balance and
    /// the mode never reached the audio.
    pub fn toggle_ab_audition(&mut self) {
        if !self.is_auditioning_b {
            self.snapshot_a = Some(self.current_snapshot());
            if self.snapshot_b.is_none() {
                // Slot B is the *flat* reference: the same chain with every
                // tonal stage neutralised. Flattening both curves (not just the
                // graphic one) is what makes the comparison work in Parametric
                // mode; the protection stages stay as they are so the switch
                // changes tone only, never level or safety.
                let mut flat_snap = self.current_snapshot();
                flat_snap.graphic_gains = [0.0; 64];
                flat_snap.preamp_db = 0.0;
                flat_snap.bass_shelf_db = 0.0;
                flat_snap.treble_shelf_db = 0.0;
                for band in &mut flat_snap.bands {
                    band.gain_db = 0.0;
                    // Zeroing a high-pass/notch still filters, so the flat
                    // reference has to switch the band off, not just its gain.
                    band.enabled = false;
                }
                self.snapshot_b = Some(flat_snap);
            }
            if let Some(b) = self.snapshot_b.clone() {
                self.apply_snapshot(&b);
                self.is_auditioning_b = true;
            }
        } else {
            self.snapshot_b = Some(self.current_snapshot());
            if let Some(a) = self.snapshot_a.clone() {
                self.apply_snapshot(&a);
                self.is_auditioning_b = false;
            }
        }
    }
    /// Switch band topology while preserving the visible curve.
    ///
    /// The old implementation changed the layout and then re-applied the
    /// selected preset, which destroyed a custom curve and left the engine's
    /// old bands active when the layout shrank. Interpolating the current
    /// gains onto the new ladder keeps the shape the user is looking at; the
    /// engine receives every new slider in the same atomic snapshot.
    pub fn set_graphic_layout(&mut self, layout: GraphicEqLayout) {
        let old_freqs = self.graphic_layout.frequencies();
        let old_count = old_freqs.len().min(self.graphic_gains.len());
        let old_gains = self.graphic_gains[..old_count].to_vec();
        let new_freqs = layout.frequencies();
        for (index, freq) in new_freqs.iter().enumerate().take(64) {
            self.graphic_gains[index] =
                presets::interpolate_curve_gain(*freq, &old_freqs[..old_count], &old_gains);
        }
        for slot in self.graphic_gains.iter_mut().skip(new_freqs.len().min(64)) {
            *slot = 0.0;
        }
        self.graphic_layout = layout;
    }

    /// Flatten the graphic curve and its shared preamp.
    pub fn reset_graphic_eq(&mut self) {
        self.push_undo();
        self.graphic_gains.fill(0.0);
        self.preamp_db = 0.0;
        self.graphic_preamp_db = 0.0;
        self.selected_preset = EqPreset::Flat;
        self.selected_custom_preset_idx = None;
    }

    /// The master preamp. The graphic mirror exists only for old saved state.
    ///
    /// The engine can represent ±30 dB. Clamping here keeps the readout, the
    /// slider and the audible gain identical instead of showing a value the
    /// DSP silently truncated.
    pub fn set_preamp(&mut self, db: f32) {
        if !db.is_finite() {
            return;
        }
        let db = db.clamp(-30.0, 30.0);
        self.preamp_db = db;
        self.graphic_preamp_db = db;
    }

    /// Enter a mode and keep the legacy flags consistent with it.
    pub fn set_eq_mode(&mut self, mode: EqMode) {
        self.eq_mode = mode;
        self.graphic_enabled = self.eq_enabled && mode == EqMode::Graphic;
    }

    /// Whether the visible/curved values need the ±24 dB range.
    ///
    /// Extended range is a display preference, but the engine always applies
    /// the stored value. Disabling it while a curve exceeds ±12 dB would draw
    /// a clamped picture of a boost that is still audible, so every restore
    /// path keeps the range open when the curve needs it.
    pub fn needs_extended_range(&self) -> bool {
        let bands = self
            .graphic_layout
            .num_bands()
            .min(self.graphic_gains.len());
        self.preamp_db.abs() > 12.0
            || self.graphic_gains[..bands]
                .iter()
                .any(|gain| gain.abs() > 12.0)
    }

    /// Install a curve read from a text file.
    ///
    /// Returns the mode the curve installed: `true` for parametric, `false`
    /// for graphic. A parametric file replaces the whole band bank (never a
    /// prefix), and a graphic file is interpolated onto the ladder the user is
    /// currently looking at, so an AutoEQ `GraphicEQ.txt` does not move every
    /// slider when the layout is 31 or 64 bands.
    ///
    /// The preamp travels with the curve: it is what keeps the imported shape
    /// from clipping, and dropping it made an imported +6 dB bass shelf play
    /// 6 dB louder than the file asked for. Static auto-headroom is switched
    /// off for the same reason the AutoEQ dialog does it — the curve already
    /// carries its own level, and attenuating it twice is not "safer", it is
    /// quieter than intended.
    pub fn apply_imported_curve(
        &mut self,
        curve: &audio_session::engine::config::ImportedCurve,
    ) -> bool {
        self.eq_enabled = true;
        if curve.is_graphic() {
            self.eq_mode = EqMode::Graphic;
            self.graphic_enabled = true;
            // The tab owns the model it renders; importing a curve of the other
            // kind must move the user to the page that now describes the sound.
            self.active_tab = EqTab::Graphic;
            let freqs = self.graphic_layout.frequencies();
            let (source_freqs, source_gains): (Vec<f32>, Vec<f32>) =
                curve.graphic.iter().copied().unzip();
            for (index, freq) in freqs.iter().enumerate().take(64) {
                self.graphic_gains[index] =
                    presets::interpolate_curve_gain(*freq, &source_freqs, &source_gains);
            }
            self.graphic_gains[freqs.len().min(64)..].fill(0.0);
            self.set_preamp(curve.preamp_db);
            self.selected_preset = EqPreset::Custom;
            self.selected_custom_preset_idx = None;
            if self.needs_extended_range() {
                self.extended_range = true;
            }
            false
        } else {
            self.eq_mode = EqMode::Parametric;
            self.graphic_enabled = false;
            self.active_tab = EqTab::Parametric;
            self.bands = curve
                .bands
                .iter()
                .map(|band| ParametricBand {
                    freq: band.frequency,
                    gain_db: band.gain_db,
                    q: band.q,
                    filter_type: band.filter_type.into(),
                    enabled: band.enabled,
                })
                .collect();
            self.set_preamp(curve.preamp_db);
            self.auto_headroom = false;
            true
        }
    }

    /// Assemble the typed independent Tone config sent to `AudioSession::set_tone_config`.
    pub fn tone_config(&self) -> ToneConfig {
        ToneConfig {
            enabled: self.tone_enabled,
            bass_gain_db: self.bass_shelf_db,
            bass_freq_hz: self.bass_freq_hz,
            bass_q: self.bass_q,
            treble_gain_db: self.treble_shelf_db,
            treble_freq_hz: self.treble_freq_hz,
            treble_q: self.treble_q,
        }
    }

    /// Snapshot the audible curve as text and a suggested filename.
    ///
    /// Parametric mode exports every band; graphic mode exports the active
    /// ladder so the file reproduces exactly what the engine is playing.
    pub fn export_curve_text(&self) -> (String, String) {
        if self.eq_mode == EqMode::Parametric && !self.bands.is_empty() {
            let preset = audio_session::engine::config::EqPreset {
                name: "ShadowPlayer parametric EQ".to_string(),
                output_device_pattern: None,
                preamp_db: self.preamp_db,
                bands: self
                    .bands
                    .iter()
                    .map(|band| audio_session::engine::config::EqBandConfig {
                        enabled: band.enabled,
                        filter_type: band.filter_type.into(),
                        frequency: band.freq,
                        gain_db: band.gain_db,
                        q: band.q,
                    })
                    .collect(),
            };
            (
                "shadowplayer-parametric.txt".to_string(),
                audio_session::engine::config::write_parametric(&preset),
            )
        } else {
            let freqs = self.graphic_layout.frequencies();
            let count = freqs.len().min(self.graphic_gains.len());
            (
                "shadowplayer-graphic.txt".to_string(),
                audio_session::engine::config::write_graphic(
                    &freqs[..count],
                    &self.graphic_gains[..count],
                ),
            )
        }
    }
}

#[cfg(test)]
mod tests;
