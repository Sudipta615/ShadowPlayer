//! Aux bus enhancer and bass management.

use crate::components::settings_tab::widgets::{
    badge_label, card_header, dual_tone_slider, segment_picker, setting_card, setting_item,
    setting_item_with_info, toggle_switch,
};
use crate::components::settings_tab::{SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use audio_session::engine::config::{CrossoverFilterType, CrossoverSlope, SummationHeadroom};
use eframe::egui::{self};

pub(super) fn render_aux_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_bar_chart,
            &tr!("Auxiliary Bus & Psychoacoustic Enhancer"),
            &tr!("Stereo soundstage widening algorithm and parallel auxiliary return loop"),
            None,
            theme,
        );

        setting_item_with_info(
            ui,
            &tr!("Stereo Field Enhancer"),
            &tr!("Mid-side psychoacoustic stereo image width expander"),
            Some(&crate::components::info_box::INFO_STEREO_WIDTH),
            theme,
            |ui| {
                let mut on = state.stereo_enhancer_enabled;
                if toggle_switch(ui, &mut on, theme) {
                    state.stereo_enhancer_enabled = on;
                    actions.stereo_enhancer_changed = Some(on);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Auxiliary Return Bus"),
            &tr!("Enable parallel effects return loop with dedicated return gain"),
            theme,
            |ui| {
                let mut on = state.aux_enabled;
                if toggle_switch(ui, &mut on, theme) {
                    state.aux_enabled = on;
                    actions.aux_changed = true;
                }
                if state.aux_enabled {
                    ui.label(tr!(Msg::S5C6D692771336A94));
                    let mut v = state.aux_return_gain;
                    if dual_tone_slider(ui, &mut v, 0.0..=2.0, 0.01, 0.0, theme) {
                        state.aux_return_gain = v;
                        actions.aux_changed = true;
                    }
                    badge_label(ui, format!("{:.2}x", state.aux_return_gain), theme);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Bus Summation Headroom"),
            &tr!(
                "Scale every mix-bus input by 1/√N or 1/N when lanes are active, trading level for headroom. Each lane's applied gain weights its share of N, so trimming a lane returns headroom to the rest. Off keeps the historical unity-per-input sum."
            ),
            theme,
            |ui| {
                let options = [
                    (SummationHeadroom::Off, "Off"),
                    (SummationHeadroom::InverseSqrt, "1/√N"),
                    (SummationHeadroom::InverseN, "1/N"),
                ];
                if segment_picker(ui, &mut state.bus_summation, &options, theme) {
                    actions.bus_summation_changed = Some(state.bus_summation);
                }
            },
        );
    });

    // Card 6: Bass Management (subwoofer integration)
}

pub(super) fn render_bass_management_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            &tr!("Bass Management & Subwoofer Integration"),
            &tr!("Route low frequencies to a subwoofer with a proper crossover instead of relying on speaker roll-off"),
            None,
            theme,
        );

        let mut changed = false;

        setting_item(
            ui,
            &tr!("Bass Management"),
            &tr!("Enable a high-pass on the mains plus a matching low-pass for the subwoofer"),
            theme,
            |ui| {
                let mut on = state.bass_management.enabled;
                if toggle_switch(ui, &mut on, theme) {
                    state.bass_management.enabled = on;
                    changed = true;
                }
            },
        );

        ui.horizontal(|ui| {
            if ui
                .button(tr!("Acoustic Alignment & Distance Setup…"))
                .clicked()
            {
                actions.open_speaker_setup = true;
            }
        });

        if state.bass_management.enabled {
            setting_item(
                ui,
                &tr!("Crossover Frequency"),
                &tr!("Hand-off point between mains and subwoofer (60–120 Hz is the usual home-theatre range)"),
                theme,
                |ui| {
                    let mut v = state.bass_management.crossover_hz;
                    if dual_tone_slider(ui, &mut v, 40.0..=200.0, 1.0, 0.0, theme) {
                        state.bass_management.crossover_hz = v;
                        changed = true;
                    }
                    badge_label(ui, format!("{:.0} Hz", state.bass_management.crossover_hz), theme);
                },
            );

            setting_item(
                ui,
                &tr!("Crossover Slope"),
                &tr!("Steeper slopes protect the mains but add group delay"),
                theme,
                |ui| {
                    let options = [
                        (CrossoverSlope::Db12, "12 dB/oct"),
                        (CrossoverSlope::Db24, "24 dB/oct"),
                        (CrossoverSlope::Db48, "48 dB/oct"),
                    ];
                    if segment_picker(ui, &mut state.bass_management.slope, &options, theme) {
                        changed = true;
                    }
                },
            );

            setting_item(
                ui,
                &tr!("Filter Topology"),
                &tr!("Linkwitz-Riley sums flat at the crossover; Butterworth is −3 dB there"),
                theme,
                |ui| {
                    let options = [
                        (CrossoverFilterType::LinkwitzRiley, "Linkwitz-Riley"),
                        (CrossoverFilterType::Butterworth, "Butterworth"),
                    ];
                    if segment_picker(ui, &mut state.bass_management.filter_type, &options, theme) {
                        changed = true;
                    }
                },
            );

            setting_item(
                ui,
                &tr!("Filter Q"),
                &tr!("1/√2 ≈ 0.707 is the Butterworth default"),
                theme,
                |ui| {
                    let mut v = state.bass_management.q;
                    if dual_tone_slider(ui, &mut v, 0.4..=1.4, 0.01, 0.0, theme) {
                        state.bass_management.q = v;
                        changed = true;
                    }
                    badge_label(ui, format!("{:.3}", state.bass_management.q), theme);
                },
            );

            setting_item(
                ui,
                &tr!("Mains High-Pass"),
                &tr!("Also high-pass the main speakers. Disable to high-pass only the sub path"),
                theme,
                |ui| {
                    let mut on = state.bass_management.mains_highpass_enabled;
                    if toggle_switch(ui, &mut on, theme) {
                        state.bass_management.mains_highpass_enabled = on;
                        changed = true;
                    }
                },
            );

            setting_item(
                ui,
                &tr!("Subwoofer Distance/Delay"),
                &tr!("Align the sub's arrival with the mains (0–50 ms; 1 ms ≈ 34 cm)"),
                theme,
                |ui| {
                    let mut v = state.bass_management.sub_delay_ms;
                    if dual_tone_slider(ui, &mut v, 0.0..=50.0, 0.1, 0.0, theme) {
                        state.bass_management.sub_delay_ms = v;
                        changed = true;
                    }
                    badge_label(
                        ui,
                        format!("{:.1} ms", state.bass_management.sub_delay_ms),
                        theme,
                    );
                },
            );

            setting_item(
                ui,
                &tr!("Subwoofer Phase"),
                &tr!("Continuously trim the sub's phase for the smoothest crossover sum"),
                theme,
                |ui| {
                    let mut v = state.bass_management.sub_phase_degrees;
                    if dual_tone_slider(ui, &mut v, 0.0..=180.0, 1.0, 0.0, theme) {
                        state.bass_management.sub_phase_degrees = v;
                        changed = true;
                    }
                    badge_label(
                        ui,
                        format!("{:.0}°", state.bass_management.sub_phase_degrees),
                        theme,
                    );
                },
            );

            setting_item(
                ui,
                &tr!("Subwoofer Polarity"),
                &tr!("Invert the sub's polarity (use instead of, not with, coarse phase)"),
                theme,
                |ui| {
                    let mut inv = state.bass_management.sub_polarity_invert;
                    if toggle_switch(ui, &mut inv, theme) {
                        state.bass_management.sub_polarity_invert = inv;
                        changed = true;
                    }
                },
            );
        }

        if changed {
            actions.bass_management_changed = Some(state.bass_management.clone());
        }
    });

    // Card 7: LFE channel
}
