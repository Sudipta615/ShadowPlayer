//! The Hardware & DAC category: backend, device, bit-perfect mode, rate
//! policy, and resampling precision.
//!
//! Façade: the bit-perfect banner lives here; each setting card below is
//! its own submodule (`device`, `rate_policy`, `resampling`, `dac`).

use super::super::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::components::settings_tab::widgets::toggle_switch;
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Sense, Stroke, Vec2};

mod dac;
mod device;
mod rate_policy;
mod resampling;

pub(in crate::components::settings_tab) fn render_output_category(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    // Card 1: Bit-Perfect Audiophile Mode Banner Card
    let bp_border = if state.bit_perfect {
        theme.bit_perfect_green
    } else {
        theme.border_card
    };
    let bp_fill = if state.bit_perfect {
        theme.bit_perfect_green.gamma_multiply(0.12)
    } else {
        theme.bg_card
    };

    let bp_frame = egui::Frame::NONE
        .fill(bp_fill)
        .stroke(Stroke::new(1.2, bp_border))
        .corner_radius(CornerRadius::same(theme.radius_xl))
        .inner_margin(egui::Margin::symmetric(
            theme.space_4xl as i8,
            theme.space_3xl as i8,
        ));

    bp_frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(32.0, 32.0), Sense::hover());
            ui.painter_at(icon_rect).rect_filled(
                icon_rect,
                CornerRadius::same(theme.radius_md),
                if state.bit_perfect { theme.bit_perfect_green } else { theme.bg_pill },
            );
            crate::components::icons::draw_speaker(
                ui,
                icon_rect.shrink2(Vec2::splat(6.0)),
                if state.bit_perfect {
                    crate::theme::on_fill(theme.bit_perfect_green)
                } else {
                    theme.accent_highlight
                },
                false,
            );

            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                    ui.label(
                        egui::RichText::new(tr!("Audiophile Bit-Perfect Direct Stream"))
                            .font(crate::theme::font(15.0))
                            .strong()
                            .color(if state.bit_perfect { theme.bit_perfect_green } else { theme.text_primary }),
                    );
                    crate::components::info_box::render_info_icon_button(
                        ui,
                        "info_bit_perfect_banner",
                        &crate::components::info_box::INFO_BIT_PERFECT,
                        theme,
                    );
                });
                ui.label(
                    egui::RichText::new(
                        if state.bit_perfect {
                            "ACTIVE: Bypassing all OS audio mixers, EQ, resampling, and digital attenuation. Audio stream delivered byte-for-byte to your DAC."
                        } else {
                            "Enable to guarantee 100% bit-exact transmission to external DACs (disables DSP, EQ, and software volume)."
                        }
                    )
                    .font(crate::theme::font(11.5))
                    .color(theme.text_muted),
                );
            });

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 32.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let mut bp = state.bit_perfect;
                    if toggle_switch(ui, &mut bp, theme) {
                        state.bit_perfect = bp;
                        actions.bit_perfect_changed = Some(bp);
                    }
                },
            );
        });
    });

    // Card 2: Driver Backend & Device
    device::render_device_card(ui, state, theme, extra, actions);
    rate_policy::render_rate_policy_card(ui, state, theme, extra, actions);
    rate_policy::render_dsd_transport_card(ui, state, theme, extra, actions);
    resampling::render_filter_shaping_card(ui, state, theme, extra, actions);
    resampling::render_apodizing_card(ui, state, theme, extra, actions);
    dac::render_dac_correction_card(ui, state, theme, extra, actions);
}
