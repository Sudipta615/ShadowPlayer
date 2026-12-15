//! DAC correction profiles.

use crate::components::glyph_button;
use crate::components::settings_tab::widgets::{
    card_header, pill_btn, setting_card, setting_item, setting_item_toggle,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self};

pub(super) fn render_dac_correction_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    _extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            |ui, r, c| crate::components::icons::draw_speaker(ui, r, c, false),
            tr!("DAC Correction Profiles"),
            tr!("Device- and rate-specific correction supplied as pre-rendered FIR profiles. This is a separate bank from room/headphone correction, so both can run and both are reported distinctly."),
            None,
            theme,
        );

        let toggle_changed = setting_item_toggle(
            ui,
            tr!("DAC Correction"),
            tr!("Enable the DAC correction bank. The engine matches a profile by output-device name and session rate, loads its FIRs on the control path, and reports the selected profile or the reason it stayed inactive."),
            theme,
            &mut state.dac_correction.enabled,
        );
        let mut correction_changed = toggle_changed;

        setting_item(
            ui,
            tr!("DAC Correction Profiles"),
            tr!("One row per profile. Device is a case-insensitive substring (empty or * matches every device); rate 0 matches any rate. Paths are separated by semicolons: one FIR per channel, or one multichannel WAV. Latency is the delay already present in the profile."),
            theme,
            |ui| {
                let mut remove = None;
                ui.vertical(|ui| {
                    if state.dac_correction.profiles.is_empty() {
                        ui.label(
                            egui::RichText::new(tr!("No DAC correction profiles"))
                                .font(crate::theme::font(11.0))
                                .color(theme.text_dim),
                        );
                    }
                    for (index, profile) in state.dac_correction.profiles.iter_mut().enumerate() {
                        let mut row_changed = false;
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{}", index + 1))
                                    .font(crate::theme::font(10.5))
                                    .color(theme.text_dim),
                            );
                            row_changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut profile.dac)
                                        .hint_text(tr!("Device match (e.g. RME ADI-2)"))
                                        .desired_width(220.0)
                                        .font(crate::theme::font(10.5)),
                                )
                                .changed();
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut profile.sample_rate)
                                        .range(0..=768_000)
                                        .speed(100.0)
                                        .suffix(" Hz"),
                                )
                                .changed();
                            if glyph_button::small_button(ui, "×", tr!("Remove")).clicked() {
                                remove = Some(index);
                            }
                        });
                        ui.horizontal(|ui| {
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut profile.latency_ms)
                                        .range(0.0..=1000.0)
                                        .speed(0.05)
                                        .suffix(" ms"),
                                )
                                .changed();
                            ui.label(
                                egui::RichText::new(tr!("depth"))
                                    .font(crate::theme::font(10.5))
                                    .color(theme.text_muted),
                            );
                            row_changed |= ui
                                .add(
                                    egui::Slider::new(&mut profile.depth, 0.0..=1.0)
                                        .show_value(true),
                                )
                                .changed();
                        });
                        let mut paths = profile.ir_paths.join("; ");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut paths)
                                    .hint_text(tr!("FIR paths, separated by semicolons"))
                                    .desired_width(f32::INFINITY)
                                    .font(crate::theme::font(10.5)),
                            )
                            .changed()
                        {
                            profile.ir_paths = paths
                                .split(';')
                                .map(str::trim)
                                .filter(|path| !path.is_empty())
                                .map(str::to_string)
                                .collect();
                            row_changed = true;
                        }
                        correction_changed |= row_changed;
                    }
                });
                if let Some(index) = remove {
                    state.dac_correction.profiles.remove(index);
                    correction_changed = true;
                }
            },
        );

        setting_item(
            ui,
            tr!("Add DAC Profile"),
            tr!("Add another device/rate profile. The first matching profile wins; keep the device match specific when several DACs share an output rate."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Add Profile"), false, theme))
                    .clicked()
                {
                    state
                        .dac_correction
                        .profiles
                        .push(audio_session::engine::config::DacCorrectionProfileConfig::default());
                    state.dac_correction.enabled = true;
                    correction_changed = true;
                }
            },
        );

        if correction_changed {
            actions.dac_correction_changed = Some(state.dac_correction.clone());
        }
    });
}
