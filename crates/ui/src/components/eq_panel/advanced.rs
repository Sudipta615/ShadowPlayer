//! The Advanced tab: extended range, headroom, dithering, and the
//! AutoEQ calibration entry point.

use super::controls::{custom_toggle_switch, gradient_horizontal_slider, render_footer_controls};
use super::{EqPanelActions, EqPanelState, EqTab};
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Margin, Sense, Stroke, Vec2};

// ─────────────────────────────────────────────────────────────────────────────
// 6. Tab 3: Advanced Settings (Max Dynamic Range, Headroom, M/S, Dither, AutoEQ)
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn render_advanced_tab(
    ui: &mut egui::Ui,
    state: &mut EqPanelState,
    actions: &mut EqPanelActions,
    theme: &Theme,
) {
    let avail_w = ui.available_width();
    let two_col = avail_w >= 540.0;
    let card_w = if two_col {
        (avail_w - 12.0) * 0.5
    } else {
        avail_w
    };

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

        // Report what the engine is actually reserving, not just that the
        // switch is on. The badge is the number the preamp card also shows.
        let ah_badge = if state.auto_headroom {
            if state.engine_headroom_db < -0.05 {
                format!("{:.1} dB applied", state.engine_headroom_db)
            } else {
                "On · nothing to reserve".to_string()
            }
        } else {
            "Off · no attenuation".to_string()
        };

        // Row 1: Extended Gain Range & Auto Headroom
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);

            // Card 1: Extended Dynamic Range (±24 dB Max Values Mode)
            render_advanced_toggle_card(
                ui,
                card_w,
                "Extended Gain Range",
                &crate::components::info_box::INFO_EXTENDED_RANGE,
                "Unlocks full ±24.0 dB boost/cut across Graphic EQ bands, Tone shelves, and Preamp.",
                if state.extended_range { "±24 dB Unlocked" } else { "±12 dB Standard" },
                state.extended_range,
                &mut state.extended_range,
                |_| {},
                theme,
            );

            // Card 2: Automatic Headroom Management
            if two_col {
                let mut ah = state.auto_headroom;
                render_advanced_toggle_card(
                    ui,
                    card_w,
                    "Static Auto Headroom",
                    &crate::components::info_box::INFO_AUTO_HEADROOM,
                    "Reserves the curve and positive-preamp peak as fixed pre-EQ attenuation. Every band keeps its shape, but the whole mix drops by that amount, so a boost does not get louder. It is not a limiter.",
                    &ah_badge,
                    ah,
                    &mut ah,
                    |v| {
                        state.auto_headroom = v;
                        actions.eq_auto_headroom_changed = Some(v);
                    },
                    theme,
                );
            }
        });

        if !two_col {
            let mut ah = state.auto_headroom;
            render_advanced_toggle_card(
                ui,
                card_w,
                "Static Auto Headroom",
                &crate::components::info_box::INFO_AUTO_HEADROOM,
                "Reserves the curve and positive-preamp peak as fixed pre-EQ attenuation. Every band keeps its shape, but the whole mix drops by that amount, so a boost does not get louder. It is not a limiter.",
                &ah_badge,
                ah,
                &mut ah,
                |v| {
                    state.auto_headroom = v;
                    actions.eq_auto_headroom_changed = Some(v);
                },
                theme,
            );
        }

        // Row 2: Output-level matching. Auto Headroom preserves curve shape
        // by lowering the whole mix; this opt-in restores its reserved level.
        let mut match_output = state.match_output_level;
        let match_active = state.auto_headroom && match_output;
        let match_badge = if match_active {
            tr!("Matching output")
        } else if state.auto_headroom {
            tr!("Off · curve shape only")
        } else {
            tr!("Needs Auto Headroom")
        };
        let match_title = tr!("Match Output Level");
        let match_help = tr!("With Static Auto Headroom, reapply the reserved boost at output level to match EQ-off loudness. Curve shape stays intact; output protection still controls peaks. Requires Static Auto Headroom.");
        render_advanced_toggle_card(
            ui,
            ui.available_width(),
            &match_title,
            &crate::components::info_box::INFO_AUTO_HEADROOM,
            &match_help,
            match_badge.as_str(),
            match_active,
            &mut match_output,
            |v| {
                state.match_output_level = v;
                actions.eq_match_output_level_changed = Some(v);
            },
            theme,
        );

        // Row 3: TPDF Triangular Dithering
        {
            let mut dit = state.dither_enabled;
            render_advanced_toggle_card(
                ui,
                ui.available_width(),
                "TPDF Triangular Dithering",
                &crate::components::info_box::INFO_DITHER,
                "Adds triangular dither before quantized output to reduce low-level quantization artifacts. Leave it off for 32-bit float output.",
                if dit { "TPDF Active" } else { "Off" },
                dit,
                &mut dit,
                |v| {
                    state.dither_enabled = v;
                    actions.dither_enabled_changed = Some(v);
                },
                theme,
            );
        }

        // Row 3: Headphone Calibration (AutoEQ Curve Database) Banner Card
        egui::Frame::NONE
            .fill(theme.bg_card_hover)
            .stroke(Stroke::new(1.0, theme.border_card))
            .corner_radius(CornerRadius::same(theme.radius_lg))
            .inner_margin(Margin::symmetric(theme.space_3xl as i8, theme.space_xl as i8))
            .show(ui, |ui| {
                ui.set_width(avail_w - 32.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_2xl, 0.0);

                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
                    crate::components::icons::draw_headphones(ui, icon_rect, theme.accent_highlight);

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xxs);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                            ui.label(
                                egui::RichText::new(tr!("AutoEQ Headphone Target Calibration"))
                                    .font(crate::theme::font(13.5))
                                    .strong()
                                    .color(theme.text_primary),
                            );
                            crate::components::info_box::render_info_icon_button(
                                ui,
                                "autoeq_calibration_card",
                                &crate::components::info_box::INFO_AUTOEQ,
                                theme,
                            );
                        });
                        ui.label(
                            egui::RichText::new(tr!("Calibrate your headphones or IEMs using Harman/Diffuse-field acoustic targets from 8,850+ measurements. Auto-detects connected headphones."))
                                .font(crate::theme::font(11.0))
                                .color(theme.text_secondary),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            egui::RichText::new(tr!("Open AutoEQ"))
                                .font(crate::theme::font(12.0))
                                .strong()
                                .color(crate::theme::on_fill(theme.accent)),
                        )
                        .fill(theme.accent)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(theme.radius_md))
                        .min_size(Vec2::new(110.0, 30.0));

                        if ui.add(btn).on_hover_text(tr!(Msg::S628A0870D33BFE83)).clicked() {
                            actions.open_autoeq_dialog = true;
                        }
                    });
                });
            });

        // ── Bottom Controls: Preamp + Tab-Specific Reset ─────────────────────
        render_footer_controls(ui, state, actions, theme, EqTab::Advanced);
    });
}

#[allow(clippy::too_many_arguments)]
fn render_advanced_toggle_card(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    info: &crate::components::info_box::InfoBoxContent,
    description: &str,
    badge_text: &str,
    is_active: bool,
    value: &mut bool,
    mut on_changed: impl FnMut(bool),
    theme: &Theme,
) {
    egui::Frame::NONE
        .fill(theme.bg_card_hover)
        .stroke(Stroke::new(
            1.0,
            if is_active {
                theme.accent.linear_multiply(0.4)
            } else {
                theme.border_card
            },
        ))
        .corner_radius(CornerRadius::same(theme.radius_lg))
        .inner_margin(Margin::symmetric(
            theme.space_2xl as i8,
            theme.space_xl as i8,
        ))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_sm);

                // Row 1: Title, Clickable Info Icon, and Toggle Switch
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                    ui.label(
                        egui::RichText::new(title)
                            .font(crate::theme::font(13.0))
                            .strong()
                            .color(theme.text_primary),
                    );
                    crate::components::info_box::render_info_icon_button(ui, title, info, theme);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if custom_toggle_switch(ui, value, title, theme) {
                            on_changed(*value);
                        }
                    });
                });

                // Row 2: Status Pill Badge
                ui.horizontal(|ui| {
                    let badge_bg = if is_active {
                        theme.accent.linear_multiply(0.2)
                    } else {
                        theme.bg_pill
                    };
                    let badge_fg = if is_active {
                        theme.accent_warm
                    } else {
                        theme.text_muted
                    };
                    egui::Frame::NONE
                        .fill(badge_bg)
                        .corner_radius(CornerRadius::same(theme.radius_sm))
                        .inner_margin(Margin::symmetric(
                            theme.space_sm as i8,
                            theme.space_xxs as i8,
                        ))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(badge_text)
                                    .font(crate::theme::font(10.5))
                                    .strong()
                                    .color(badge_fg),
                            );
                        });
                });

                // Row 3: Description text
                ui.label(
                    egui::RichText::new(description)
                        .font(crate::theme::font(11.0))
                        .color(theme.text_secondary),
                );
            });
        });
}

/// Compact variant used by Tone & Acoustics: slimmer padding and spacing,
/// with exactly the same controls and response as [`render_slider_card`].
#[allow(clippy::too_many_arguments)]
pub(super) fn render_slim_slider_card(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    info: &crate::components::info_box::InfoBoxContent,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
    left_lbl: &str,
    center_lbl: &str,
    right_lbl: &str,
    format_val: impl Fn(f32) -> String,
    on_changed: impl FnMut(f32),
    theme: &Theme,
) {
    render_slider_card_styled(
        ui,
        width,
        title,
        info,
        value,
        range,
        default_val,
        left_lbl,
        center_lbl,
        right_lbl,
        format_val,
        on_changed,
        theme,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_slider_card_styled(
    ui: &mut egui::Ui,
    width: f32,
    title: &str,
    info: &crate::components::info_box::InfoBoxContent,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
    left_lbl: &str,
    center_lbl: &str,
    right_lbl: &str,
    format_val: impl Fn(f32) -> String,
    mut on_changed: impl FnMut(f32),
    theme: &Theme,
    slim: bool,
) {
    let horizontal_padding = if slim {
        theme.space_md
    } else {
        theme.space_2xl
    } as i8;
    let vertical_padding = if slim { theme.space_xs } else { theme.space_lg } as i8;
    let inner_gap = if slim {
        theme.space_xxs
    } else {
        theme.space_xs
    };
    let add_space = if slim { 0.0 } else { 2.0 };
    let inner_w = (width - f32::from(horizontal_padding) * 2.0).max(80.0);

    let paint_readout = |ui: &mut egui::Ui, val: &mut f32, notify: &mut dyn FnMut(f32)| {
        let id = ui.make_persistent_id(title).with("slider_num_edit");
        let is_editing = ui.data(|d| d.get_temp::<bool>(id.with("editing")).unwrap_or(false));
        if is_editing {
            let mut text = ui
                .data(|d| d.get_temp::<String>(id.with("text")))
                .unwrap_or_else(|| format!("{:.1}", *val));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .desired_width(50.0)
                    .font(crate::theme::mono_font(if slim { 10.5 } else { 11.0 })),
            );
            if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Ok(parsed) = text.trim().parse::<f32>() {
                    *val = parsed.clamp(*range.start(), *range.end());
                    notify(*val);
                }
                ui.data_mut(|d| d.insert_temp(id.with("editing"), false));
            } else {
                ui.data_mut(|d| d.insert_temp(id.with("text"), text));
            }
        } else {
            let resp = ui.add(
                egui::Label::new(
                    egui::RichText::new(format_val(*val))
                        .font(crate::theme::font(if slim { 11.0 } else { 12.0 }))
                        .color(theme.text_secondary),
                )
                .sense(Sense::click()),
            );
            // The value is a button (it opens the inline editor), so it needs
            // a button role and a name, not just hover text.
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format_val(*val))
            });
            if resp
                .on_hover_text(tr!("Click to type exact numeric value"))
                .clicked()
            {
                ui.data_mut(|d| {
                    d.insert_temp(id.with("editing"), true);
                    d.insert_temp(id.with("text"), format!("{:.1}", *val));
                });
            }
        }
    };

    egui::Frame::NONE
        .fill(theme.bg_card_hover)
        .stroke(Stroke::new(1.0, theme.border_card))
        .corner_radius(CornerRadius::same(theme.radius_lg))
        .inner_margin(Margin::symmetric(horizontal_padding, vertical_padding))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, inner_gap);

                // Row 1: Title + Clickable Info Icon (+ inline readout on slim cards)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_xs, 0.0);
                    ui.label(
                        egui::RichText::new(title)
                            .font(crate::theme::font(if slim { 12.0 } else { 13.5 }))
                            .strong()
                            .color(theme.text_primary),
                    );
                    crate::components::info_box::render_info_icon_button(ui, title, info, theme);
                    if slim {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            paint_readout(ui, value, &mut on_changed);
                        });
                    }
                });

                // Row 2: Range Labels (-12dB ... 0dB ... +12dB or -24dB ... 0dB ... +24dB)
                let label_size = if slim { 9.5 } else { 10.5 };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(left_lbl)
                            .font(crate::theme::font(label_size))
                            .color(theme.text_muted),
                    );
                    let avail_mid = (ui.available_width() - 48.0).max(40.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_mid, if slim { 12.0 } else { 14.0 }),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.label(
                                egui::RichText::new(center_lbl)
                                    .font(crate::theme::font(label_size))
                                    .color(theme.text_muted),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(right_lbl)
                                .font(crate::theme::font(label_size))
                                .color(theme.text_muted),
                        );
                    });
                });

                // Row 3: Gradient Slider
                if add_space > 0.0 {
                    ui.add_space(add_space);
                }
                if gradient_horizontal_slider(ui, value, range.clone(), default_val, theme) {
                    on_changed(*value);
                }

                // Row 4: Numeric Readout Centered Below Slider on standard cards
                if !slim {
                    ui.add_space(1.0);
                    ui.vertical_centered(|ui| {
                        paint_readout(ui, value, &mut on_changed);
                    });
                }
            });
        });
}
