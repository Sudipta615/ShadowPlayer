//! Multitrack lane mixer and sidechain ducking.

use crate::components::settings_tab::widgets::{
    badge_label, card_header, dual_tone_slider, pill_btn, setting_card, setting_item,
    setting_item_with_info,
};
use crate::components::settings_tab::{
    LaneState, SettingsTabActions, SettingsTabState, LANE_SLOTS,
};
use crate::theme::Theme;
use audio_session::engine::AudioSource;
use eframe::egui::{self, Vec2};

pub(super) fn render_lane_mixer_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            tr!("Multitrack Lane Mixer"),
            tr!(
                "Adjust individual input tracks, gain attenuation, stereo panning, and mute states"
            ),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Add Audio Source File"),
            tr!("Ingest secondary stems, reference tracks, or voice commentary channels"),
            theme,
            |ui| {
                let edit = egui::TextEdit::singleline(&mut state.add_track_path)
                    .hint_text(tr!(Msg::S55955311908B0E1F))
                    .desired_width(180.0)
                    .font(crate::theme::font(12.0));
                ui.add(edit);
                if ui
                    .add(pill_btn(tr!(Msg::S3C92D2852EC673DE), false, theme))
                    .clicked()
                    && !state.add_track_path.is_empty()
                {
                    // The panel owns the lane→slot mapping: recording the
                    // source beside its slot is what lets the lane (and its
                    // trim) come back on the next launch. The engine honours
                    // the requested slot instead of picking the first free
                    // one, so the two mappings cannot drift apart.
                    if let Some(slot) = state.first_free_lane_slot() {
                        let path = std::path::PathBuf::from(&state.add_track_path);
                        if let Some(lane) = state.lane_state_mut(slot) {
                            lane.source = Some(path.clone());
                        }
                        actions.add_track = Some((slot, AudioSource::File(path)));
                    }
                }
            },
        );

        setting_item(
            ui,
            tr!("Active Channel Slot"),
            tr!("Select mixer channel strip to control"),
            theme,
            |ui| {
                // Slots 0/1 are the transition pair; lanes run to the engine's
                // bus bound, and a higher slot would be silently ignored.
                let last_slot = (LANE_SLOTS - 1) as f32;
                let mut slot = state.track_slot as f32;
                if ui
                    .add(
                        egui::DragValue::new(&mut slot)
                            .range(2.0..=last_slot)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.track_slot = slot as u8;
                }
                badge_label(
                    ui,
                    tr_args!("Slot #{slot}", "slot" => state.track_slot),
                    theme,
                );
                if ui
                    .add(pill_btn(tr!(Msg::SB4BA4B46A7C22BDB), false, theme))
                    .clicked()
                {
                    let slot = state.track_slot;
                    actions.remove_track = Some(slot);
                    // The lane is gone, so its source and trim must not haunt
                    // the slot when a later lane lands there.
                    if let Some(lane) = state.lane_state_mut(slot) {
                        *lane = LaneState::default();
                    }
                }
            },
        );

        setting_item(
            ui,
            tr!("Channel Gain & Pan"),
            tr!("Fine-tune channel volume level and stereo pan balance"),
            theme,
            |ui| {
                let slot = state.track_slot;
                // Each slider owns its row. Put the readouts above the rail on
                // narrow panes so even the longest dB value stays on one line.
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = theme.space_sm;
                    let mut gain = state.lane_state(slot).gain;
                    if lane_slider(ui, tr!(Msg::S05EEC723A5F2B92C), &mut gain, true, theme) {
                        if let Some(trim) = state.lane_state_mut(slot) {
                            trim.gain = gain;
                        }
                        actions.track_gain_changed = Some((slot, gain));
                    }
                    let mut pan = state.lane_state(slot).pan;
                    if lane_slider(ui, tr!(Msg::S2DFAE419ECFC86C2), &mut pan, false, theme) {
                        if let Some(trim) = state.lane_state_mut(slot) {
                            trim.pan = pan;
                        }
                        actions.track_pan_changed = Some((slot, pan));
                    }
                });
            },
        );

        setting_item(
            ui,
            tr!("Channel Status"),
            tr!("Mute and active playback enable state"),
            theme,
            |ui| {
                let slot = state.track_slot;
                let mut m = state.lane_state(slot).muted;
                if ui.checkbox(&mut m, tr!("Mute")).changed() {
                    if let Some(trim) = state.lane_state_mut(slot) {
                        trim.muted = m;
                    }
                    actions.track_mute_changed = Some((slot, m));
                }
                let mut a = state.lane_state(slot).active;
                if ui.checkbox(&mut a, tr!("Active")).changed() {
                    if let Some(trim) = state.lane_state_mut(slot) {
                        trim.active = a;
                    }
                    actions.track_active_changed = Some((slot, a));
                }
            },
        );
    });

    // Card 2: Sidechain Ducking Compressor
}

pub(super) fn render_sidechain_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_trending_up,
            tr!("Sidechain Ducking Compressor"),
            tr!("Automatically reduces background music level when voice or commentary channel speaks"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Trigger Source Slot"),
            tr!("Mixer channel monitored to trigger ducking attenuation"),
            theme,
            |ui| {
                let mut slot = state.duck_source_slot as f32;
                if ui
                    .add(
                        egui::DragValue::new(&mut slot)
                            .range(0.0..=15.0)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.duck_source_slot = slot as u8;
                }
                badge_label(
                    ui,
                    tr_args!("Source #{slot}", "slot" => state.duck_source_slot),
                    theme,
                );
            },
        );

        setting_item_with_info(
            ui,
            tr!("Threshold & Depth"),
            tr!("Level that activates ducking (dB) and total volume reduction depth (dB)"),
            Some(&crate::components::info_box::INFO_DUCKING),
            theme,
            |ui| {
                ui.label(tr!(Msg::SC4B836D6B794CF46));
                let mut t = state.duck_threshold_db;
                if ui
                    .add(
                        egui::DragValue::new(&mut t)
                            .speed(0.5)
                            .suffix(" dB")
                            .range(-60.0..=0.0)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.duck_threshold_db = t;
                }
                ui.label(tr!(Msg::S2DB356921ECFD550));
                let mut d = state.duck_depth_db;
                if ui
                    .add(
                        egui::DragValue::new(&mut d)
                            .speed(0.5)
                            .suffix(" dB")
                            .range(0.0..=30.0)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.duck_depth_db = d;
                }
            },
        );

        setting_item(
            ui,
            tr!("Attack & Release Envelope"),
            tr!("Reaction speed (ms) and recovery return time (ms)"),
            theme,
            |ui| {
                ui.label(tr!(Msg::SAB0AFE53776CF2E5));
                let mut a = state.duck_attack_ms;
                if ui
                    .add(
                        egui::DragValue::new(&mut a)
                            .speed(1.0)
                            .suffix(" ms")
                            .range(1.0..=100.0)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.duck_attack_ms = a;
                }
                ui.label(tr!(Msg::SBE02DA81DAB96BEC));
                let mut r = state.duck_release_ms;
                if ui
                    .add(
                        egui::DragValue::new(&mut r)
                            .speed(5.0)
                            .suffix(" ms")
                            .range(10.0..=1000.0)
                            .min_size(Vec2::new(76.0, 24.0)),
                    )
                    .changed()
                {
                    state.duck_release_ms = r;
                }
                if ui
                    .add(pill_btn(tr!(Msg::S63C434143EE5AFE5), false, theme))
                    .clicked()
                {
                    actions.duck_tracks = true;
                }
            },
        );
    });

    // Card 3: Stereo Image Enhancer & Aux
}

fn lane_slider(
    ui: &mut egui::Ui,
    label: String,
    value: &mut f32,
    is_gain: bool,
    theme: &Theme,
) -> bool {
    let width = ui.available_width();
    let stacked = width < 340.;
    let mut changed = false;
    let slider = |ui: &mut egui::Ui, value: &mut f32, rail: f32| {
        // Lane gain is a linear weight capped at unity. Pan is bipolar.
        if is_gain {
            dual_tone_slider(ui, value, 0.0..=1.0, 0.01, rail, theme)
        } else {
            dual_tone_slider(ui, value, -1.0..=1.0, 0.02, rail, theme)
        }
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        if !stacked {
            changed = slider(ui, value, width - 225.);
        }
        let text = if is_gain {
            let db = if *value <= 0.0001 {
                "-∞".to_owned()
            } else {
                format!("{:.1}", 20. * value.log10())
            };
            format!("{value:.2}x · {db} dB")
        } else {
            format!("{value:+.2}")
        };
        badge_label(ui, text, theme);
    });
    if stacked {
        changed = slider(ui, value, width);
    }
    changed
}
