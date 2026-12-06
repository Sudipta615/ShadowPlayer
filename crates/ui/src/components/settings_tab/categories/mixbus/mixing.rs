//! LFE channel and up/down mixing.

use crate::components::settings_tab::widgets::{
    badge_label, card_header, dual_tone_slider, segment_picker, setting_card, setting_item,
    toggle_switch,
};
use crate::components::settings_tab::{SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use audio_session::engine::config::ChannelMixTemplate;
use eframe::egui::{self};

pub(super) fn render_lfe_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            &tr!("LFE Channel"),
            &tr!("Gain and low-pass for content that already carries a dedicated .1 channel"),
            None,
            theme,
        );

        let mut changed = false;

        setting_item(
            ui,
            &tr!("LFE Processing"),
            &tr!("Apply gain and an optional low-pass to LFE-role channels"),
            theme,
            |ui| {
                let mut on = state.lfe.enabled;
                if toggle_switch(ui, &mut on, theme) {
                    state.lfe.enabled = on;
                    changed = true;
                }
            },
        );

        if state.lfe.enabled {
            setting_item(
                ui,
                &tr!("LFE Gain"),
                &tr!("Trim the .1 channel relative to the other speakers"),
                theme,
                |ui| {
                    let mut v = state.lfe.gain_db;
                    if dual_tone_slider(ui, &mut v, -20.0..=20.0, 0.5, 0.0, theme) {
                        state.lfe.gain_db = v;
                        changed = true;
                    }
                    badge_label(ui, format!("{:+.1} dB", state.lfe.gain_db), theme);
                },
            );

            let mut lp_on = state.lfe.crossover_hz.is_some();
            let mut lp_hz = state.lfe.crossover_hz.unwrap_or(120.0);
            setting_item(
                ui,
                &tr!("LFE Low-Pass"),
                &tr!("Standard LFE content is band-limited to 120 Hz"),
                theme,
                |ui| {
                    if toggle_switch(ui, &mut lp_on, theme) {
                        changed = true;
                    }
                    if lp_on {
                        let mut hz = lp_hz;
                        if dual_tone_slider(ui, &mut hz, 40.0..=200.0, 1.0, 0.0, theme) {
                            lp_hz = hz;
                            changed = true;
                        }
                        badge_label(ui, format!("{:.0} Hz", lp_hz), theme);
                    }
                },
            );
            if changed {
                state.lfe.crossover_hz = if lp_on { Some(lp_hz) } else { None };
            }
        }

        if changed {
            actions.lfe_changed = Some(state.lfe.clone());
        }
    });

    // Card 8: Up / Down Mixing
}

pub(super) fn render_updown_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            &tr!("Up / Down Mixing"),
            &tr!("Convert between stereo and multichannel with a deterministic, spec-based matrix"),
            None,
            theme,
        );

        let mut changed = false;

        setting_item(
            ui,
            &tr!("Channel Mapping"),
            &tr!("Identity by default; ITU-R BS.775 folds multichannel to stereo and can build 5.1/7.1 from stereo"),
            theme,
            |ui| {
                let mut on = state.channel_mix.enabled;
                if toggle_switch(ui, &mut on, theme) {
                    state.channel_mix.enabled = on;
                    changed = true;
                }
            },
        );

        if state.channel_mix.enabled {
            setting_item(
                ui,
                &tr!("Mapping Template"),
                &tr!("Choose the up-mix or down-mix matrix applied at the output boundary"),
                theme,
                |ui| {
                    let options = [
                        (ChannelMixTemplate::ItuBs775, "ITU-R BS.775"),
                        (ChannelMixTemplate::StereoToFiveOne, "Stereo → 5.1"),
                        (ChannelMixTemplate::StereoToSevenOne, "Stereo → 7.1"),
                        (
                            ChannelMixTemplate::StereoToSevenPointOneFour,
                            "Stereo → 7.1.4",
                        ),
                        (ChannelMixTemplate::FiveOneToStereo, "5.1 → Stereo"),
                        (ChannelMixTemplate::SevenOneToStereo, "7.1 → Stereo"),
                        (
                            ChannelMixTemplate::SevenPointOneFourToStereo,
                            "7.1.4 → Stereo",
                        ),
                    ];
                    if segment_picker(ui, &mut state.channel_mix.template, &options, theme) {
                        changed = true;
                    }
                },
            );
        }

        if changed {
            actions.channel_mix_changed = Some(state.channel_mix.clone());
        }
    });
}
