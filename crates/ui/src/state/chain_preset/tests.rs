use super::*;
use crate::components::eq_panel::ParametricBand;
use audio_session::engine::config::{CrossfeedProfile, EqMode};
use audio_session::engine::dsp::equalizer::EqFilterType;
use audio_session::engine::dsp::limiter::LimiterMode;

fn engaged_panel() -> EqPanelState {
    let mut panel = EqPanelState {
        eq_enabled: true,
        graphic_enabled: true,
        preamp_db: -6.5,
        auto_headroom: false,
        bass_shelf_db: 3.0,
        treble_shelf_db: -2.0,
        stereo_width: 1.4,
        balance: -0.2,
        limiter_enabled: true,
        limiter_mode: LimiterMode::Saturate,
        limiter_ceiling_db: -0.3,
        compressor_enabled: true,
        crossfeed_enabled: true,
        crossfeed_profile: CrossfeedProfile::Jmeier,
        crossfeed_freq: 620.0,
        correction_enabled: true,
        correction_depth: 0.75,
        correction_ir_path: "/irs/room.wav".to_string(),
        ..EqPanelState::default()
    };
    panel.comp_threshold[0] = -30.0;
    panel.comp_ratio[2] = 6.0;
    panel.comp_stereo_link[1] = false;
    panel.bands[3] = ParametricBand {
        freq: 250.0,
        gain_db: -4.5,
        q: 1.8,
        filter_type: EqFilterType::Notch,
        enabled: false,
    };
    panel.graphic_gains[5] = 7.5;
    panel
}

fn engaged_settings() -> SettingsTabState {
    let mut settings = SettingsTabState::default();
    settings.bass_management.enabled = true;
    settings.bass_management.crossover_hz = 95.0;
    settings.bass_management.sub_delay_ms = 12.5;
    settings.lfe.enabled = true;
    settings.lfe.gain_db = -4.0;
    settings.lfe.crossover_hz = Some(120.0);
    settings.channel_mix.enabled = true;
    settings
}

#[test]
fn capture_then_apply_restores_the_whole_chain() {
    let panel = engaged_panel();
    let settings = engaged_settings();
    let preset = ChainPreset::capture("Headphones", "HD650", &panel, &settings);

    // Wipe everything, then apply: every engaged field must come back.
    let mut panel2 = EqPanelState::default();
    let mut settings2 = SettingsTabState::default();
    preset.apply(&mut panel2, &mut settings2);

    assert_eq!(panel2.preamp_db, -6.5);
    assert!(!panel2.auto_headroom);
    assert_eq!(panel2.bass_shelf_db, 3.0);
    assert_eq!(panel2.balance, -0.2);
    assert_eq!(panel2.limiter_mode, LimiterMode::Saturate);
    assert_eq!(panel2.comp_threshold[0], -30.0);
    assert_eq!(panel2.comp_ratio[2], 6.0);
    assert!(!panel2.comp_stereo_link[1]);
    assert_eq!(panel2.crossfeed_profile, CrossfeedProfile::Jmeier);
    assert_eq!(panel2.crossfeed_freq, 620.0);
    assert_eq!(panel2.correction_depth, 0.75);
    assert_eq!(panel2.correction_ir_path, "/irs/room.wav");
    assert_eq!(panel2.bands[3].filter_type, EqFilterType::Notch);
    assert_eq!(panel2.bands[3].gain_db, -4.5);
    assert!(!panel2.bands[3].enabled);
    assert_eq!(panel2.graphic_gains[5], 7.5);

    assert!(settings2.bass_management.enabled);
    assert_eq!(settings2.bass_management.crossover_hz, 95.0);
    assert_eq!(settings2.bass_management.sub_delay_ms, 12.5);
    assert_eq!(settings2.lfe.gain_db, -4.0);
    assert_eq!(settings2.lfe.crossover_hz, Some(120.0));
    assert!(settings2.channel_mix.enabled);

    // And a re-capture must be byte-identical.
    let again = ChainPreset::capture("Headphones", "HD650", &panel2, &settings2);
    assert_eq!(again, preset);
}

#[test]
fn applying_never_mutates_untouched_panel_fields() {
    let preset = ChainPreset::capture(
        "Flat",
        "",
        &EqPanelState::default(),
        &SettingsTabState::default(),
    );
    let mut panel = EqPanelState {
        is_open: true,
        window_pos: Some([10.0, 20.0]),
        active_tab: crate::components::eq_panel::EqTab::Dynamics,
        selected_custom_preset_idx: Some(2),
        extended_range: true,
        ..EqPanelState::default()
    };

    preset.apply(&mut panel, &mut SettingsTabState::default());

    // Presentation state is not part of the chain and must survive.
    assert!(panel.is_open);
    assert_eq!(panel.window_pos, Some([10.0, 20.0]));
    assert_eq!(panel.selected_custom_preset_idx, Some(2));
    assert!(panel.extended_range);
}

#[test]
fn preset_json_tolerates_missing_fields() {
    // A preset written by an older build: only a name and a preamp.
    let json = r#"{"name":"Legacy","eq":{"preamp_db":-3.0}}"#;
    let preset: ChainPreset = serde_json::from_str(json).unwrap();
    assert_eq!(preset.name, "Legacy");
    assert_eq!(preset.eq.preamp_db, -3.0);
    assert_eq!(preset.eq.eq_mode, None);
    let mut panel = EqPanelState::default();
    preset.eq.apply_to(&mut panel);
    assert_eq!(panel.eq_mode, EqMode::Parametric);
    // Missing pieces fall back to the panel defaults, not to zeros.
    let defaults = EqPanelState::default();
    assert_eq!(preset.eq.auto_headroom, defaults.auto_headroom);
    assert_eq!(preset.eq.bands.len(), defaults.bands.len());
    assert_eq!(preset.channel_mix, ChannelMixConfig::default());
}

#[test]
fn round_trips_through_json() {
    let preset = ChainPreset::capture(
        "Speakers",
        "living room",
        &engaged_panel(),
        &engaged_settings(),
    );
    let json = serde_json::to_string(&preset).unwrap();
    let back: ChainPreset = serde_json::from_str(&json).unwrap();
    assert_eq!(back, preset);
}

#[test]
fn upsert_replaces_case_insensitively() {
    let mut presets = Vec::new();
    let mut p = ChainPreset::capture(
        "Speakers",
        "",
        &EqPanelState::default(),
        &SettingsTabState::default(),
    );
    let idx = upsert(&mut presets, p.clone());
    assert_eq!(idx, 0);

    p.eq.preamp_db = -4.0;
    p.name = "speakers".to_string();
    let idx = upsert(&mut presets, p.clone());
    assert_eq!(idx, 0, "same name should overwrite");
    assert_eq!(presets.len(), 1);
    assert_eq!(presets[0].eq.preamp_db, -4.0);
}

/// The EQ snapshot must survive a save/restore cycle in full: the bands in
/// particular are what AutoEQ targets, and losing them meant a measured
/// correction silently vanished on restart.
#[test]
fn eq_persistence_round_trips_the_whole_chain() {
    use crate::components::eq_panel::PersistentEqState;

    let panel = engaged_panel();
    let json = serde_json::to_string(&PersistentEqState::from(&panel)).unwrap();
    let parsed: PersistentEqState = serde_json::from_str(&json).unwrap();

    let mut restored = EqPanelState::default();
    parsed.apply_to(&mut restored);

    assert_eq!(restored.bands[3].freq, 250.0);
    assert_eq!(restored.bands[3].gain_db, -4.5);
    assert_eq!(restored.bands[3].filter_type, EqFilterType::Notch);
    assert!(!restored.bands[3].enabled);
    assert_eq!(restored.limiter_mode, LimiterMode::Saturate);
    assert_eq!(restored.limiter_ceiling_db, -0.3);
    assert_eq!(restored.comp_ratio[2], 6.0);
    assert!(!restored.comp_stereo_link[1]);
    assert_eq!(restored.crossfeed_freq, 620.0);
    assert_eq!(restored.correction_ir_path, "/irs/room.wav");
}

#[test]
fn a_track_gain_reaches_the_preamp_of_both_modes() {
    for mode in [EqMode::Graphic, EqMode::Parametric] {
        let mut chain = ChainEq {
            eq_enabled: true,
            eq_mode: Some(mode),
            ..Default::default()
        };
        chain.add_track_gain(-4.0);
        let mut panel = EqPanelState::default();
        chain.apply_to(&mut panel);
        assert_eq!(panel.eq_mode, mode);
        assert!((panel.preamp_db - (-4.0)).abs() < 1e-6);
    }
}

#[test]
fn a_legacy_chain_takes_its_preamp_from_the_audible_stage() {
    let mut graphic = ChainEq {
        eq_enabled: false,
        graphic_enabled: true,
        preamp_db: -3.0,
        graphic_preamp_db: -8.0,
        ..Default::default()
    };
    graphic.eq_mode = None;
    let mut panel = EqPanelState::default();
    graphic.apply_to(&mut panel);
    assert_eq!(panel.eq_mode, EqMode::Graphic);
    assert!(panel.eq_enabled, "the legacy graphic layer was audible");
    assert_eq!(panel.preamp_db, -8.0);

    let mut parametric = ChainEq {
        eq_enabled: true,
        preamp_db: 0.0,
        graphic_preamp_db: -6.0,
        ..Default::default()
    };
    parametric.eq_mode = None;
    let mut panel = EqPanelState::default();
    parametric.apply_to(&mut panel);
    assert_eq!(panel.eq_mode, EqMode::Parametric);
    assert_eq!(panel.preamp_db, 0.0);
}

#[test]
fn applying_a_chain_with_an_extreme_graphic_band_widens_the_visible_range() {
    let mut panel = EqPanelState {
        extended_range: false,
        ..Default::default()
    };
    let mut chain = ChainEq {
        eq_enabled: true,
        eq_mode: Some(EqMode::Graphic),
        ..Default::default()
    };
    chain.graphic_gains[0] = 18.0;
    chain.apply_to(&mut panel);
    assert!(panel.extended_range);
    assert!((panel.graphic_gains[0] - 18.0).abs() < 1e-6);
}

#[test]
fn a_64_band_autoeq_bank_survives_persistence_and_chain_presets() {
    use crate::components::eq_panel::PersistentEqState;

    let mut panel = EqPanelState {
        eq_enabled: true,
        eq_mode: EqMode::Parametric,
        ..EqPanelState::default()
    };
    panel.bands = (0..64)
        .map(|i| ParametricBand {
            freq: 20.0 * 2.0f32.powf(i as f32 / 6.0),
            gain_db: 0.25 * i as f32 - 6.0,
            q: 4.0,
            filter_type: EqFilterType::Peaking,
            enabled: true,
        })
        .collect();

    let json = serde_json::to_string(&PersistentEqState::from(&panel)).unwrap();
    let parsed: PersistentEqState = serde_json::from_str(&json).unwrap();
    let mut restored = EqPanelState::default();
    parsed.apply_to(&mut restored);
    assert_eq!(restored.bands.len(), 64);
    assert!((restored.bands[63].gain_db - 9.75).abs() < 1e-5);

    let chain = ChainPreset::capture("AutoEQ", "", &panel, &SettingsTabState::default());
    let mut applied = EqPanelState::default();
    chain.apply(&mut applied, &mut SettingsTabState::default());
    assert_eq!(applied.bands.len(), 64);
    assert!((applied.bands[63].freq - panel.bands[63].freq).abs() < 1e-3);
    assert!((applied.bands[63].gain_db - 9.75).abs() < 1e-5);
}

/// A payload written before the chain fields existed must not fail to
/// parse: `serde_json::from_str` errors are swallowed at the call site, so
/// a hard failure would silently reset every EQ setting the user had.
#[test]
fn eq_persistence_tolerates_a_legacy_payload() {
    use crate::components::eq_panel::PersistentEqState;

    let mut value =
        serde_json::to_value(PersistentEqState::from(&EqPanelState::default())).unwrap();
    let obj = value.as_object_mut().unwrap();
    for key in [
        "eq_mode",
        "bands",
        "limiter_lookahead_ms",
        "comp_threshold",
        "comp_stereo_link",
        "crossfeed_freq",
        "correction_depth",
    ] {
        obj.remove(key);
    }

    let parsed: PersistentEqState =
        serde_json::from_value(value).expect("legacy payload must still load");
    assert_eq!(
        parsed.eq_mode, None,
        "a missing mode is not a fresh Graphic"
    );

    let mut restored = EqPanelState::default();
    parsed.apply_to(&mut restored);
    assert_eq!(restored.eq_mode, EqMode::Parametric);

    // Missing fields fall back to the fresh panel's values, not to zero.
    let fresh = EqPanelState::default();
    assert_eq!(restored.limiter_lookahead_ms, fresh.limiter_lookahead_ms);
    assert_eq!(restored.crossfeed_freq, fresh.crossfeed_freq);
    assert_eq!(restored.correction_depth, fresh.correction_depth);
    assert_eq!(restored.bands[0].freq, fresh.bands[0].freq);
    assert_eq!(restored.bands[9].freq, fresh.bands[9].freq);
    assert_eq!(restored.comp_threshold, fresh.comp_threshold);
}

#[test]
fn summary_names_the_engaged_blocks() {
    let preset = ChainPreset::capture("x", "", &engaged_panel(), &engaged_settings());
    let s = preset.summary();
    for needle in ["graphic", "limiter", "compressor", "crossfeed", "sub"] {
        assert!(s.contains(needle), "summary {s:?} missing {needle:?}");
    }
    assert!(
        !s.contains("parametric EQ"),
        "summary {s:?} must name only the active curve source"
    );

    let mut parametric_panel = engaged_panel();
    parametric_panel.set_eq_mode(EqMode::Parametric);
    let parametric =
        ChainPreset::capture("p", "", &parametric_panel, &engaged_settings()).summary();
    assert!(parametric.contains("parametric EQ"));
    assert!(!parametric.contains("graphic"));

    // The default panel now arms the true-peak limiter, so a genuinely
    // flat chain is the default with that guard explicitly bypassed.
    let flat_panel = EqPanelState {
        limiter_enabled: false,
        ..Default::default()
    };
    let flat = ChainPreset::capture("flat", "", &flat_panel, &SettingsTabState::default());
    assert_eq!(flat.summary(), "flat");
}

#[test]
fn named_chain_restores_the_entire_creative_insert() {
    let mut panel = EqPanelState::default();
    panel.fx.chorus.enabled = true;
    panel.fx.flanger.enabled = true;
    panel.fx.phaser.enabled = true;
    panel.fx.delay.enabled = true;
    panel.fx.delay.time_ms = 412.5;
    panel.fx.distortion.enabled = true;
    panel.fx.distortion.drive = 2.0;
    let expected = panel.fx;
    let mut settings = SettingsTabState::default();
    let preset = ChainPreset::capture("FX", "", &panel, &settings);
    let restored: ChainPreset =
        serde_json::from_str(&serde_json::to_string(&preset).unwrap()).unwrap();
    panel.fx = Default::default();
    restored.apply(&mut panel, &mut settings);
    assert_eq!(panel.fx, expected);
    assert!(restored.summary().contains(&tr!("Creative Effects")));
}

#[test]
fn legacy_chain_does_not_inherit_the_last_insert() {
    let preset: ChainPreset =
        serde_json::from_str(r#"{"name":"Legacy","eq":{"preamp_db":-3.0}}"#).unwrap();
    let mut panel = EqPanelState::default();
    panel.fx.delay.enabled = true;
    preset.apply(&mut panel, &mut SettingsTabState::default());
    assert!(!panel.fx.any_enabled());
    assert_eq!(panel.preamp_db, -3.0);
}
