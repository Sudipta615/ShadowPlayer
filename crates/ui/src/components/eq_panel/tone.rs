//! The Tone & Acoustics tab: bass/treble shelves, stereo width, and balance.

use super::advanced::render_slider_card;
use super::controls::{choice_pill, custom_toggle_switch, render_footer_controls};
use super::presets::{apply_bass_punch_preset, bass_punch_is_active};
use super::{EqPanelActions, EqPanelState, EqTab};
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Margin, Stroke, Vec2};

// ─────────────────────────────────────────────────────────────────────────────
// 6. Tab 2: Tone & Acoustics (Bass, Treble, Stereo Width, Balance + Extras)
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn render_tone_acoustics_tab(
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

    let tone_max = if state.extended_range { 24.0 } else { 12.0 };
    let tone_range = -tone_max..=tone_max;
    let min_lbl = if state.extended_range {
        "-24dB"
    } else {
        "-12dB"
    };
    let max_lbl = if state.extended_range {
        "+24dB"
    } else {
        "+12dB"
    };

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

        // ── Independent Tone Enable Header ────────────────────────────────────
        egui::Frame::NONE
            .fill(theme.bg_card_hover)
            .stroke(Stroke::new(1.0, theme.border_card))
            .corner_radius(CornerRadius::same(theme.radius_lg))
            .inner_margin(Margin::symmetric(
                theme.space_2xl as i8,
                theme.space_md as i8,
            ))
            .show(ui, |ui| {
                ui.set_width(avail_w - 28.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                    ui.label(
                        egui::RichText::new(tr!("Tone Controls"))
                            .font(crate::theme::font(13.5))
                            .strong()
                            .color(theme.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if custom_toggle_switch(
                            ui,
                            &mut state.tone_enabled,
                            &tr!("Tone Controls"),
                            theme,
                        ) {
                            actions.tone_config_changed = true;
                        }
                        // One click for the pair that makes bass punch:
                        // the tuned shelf, protected by Dynamic Bass.
                        let punch = choice_pill(
                            ui,
                            &tr!("Bass Punch"),
                            bass_punch_is_active(state),
                            theme.accent_warm,
                            theme,
                        )
                        .on_hover_text(tr!(
                            "Applies the 100 Hz bass shelf and Dynamic Bass limiting."
                        ));
                        if punch.clicked() {
                            apply_bass_punch_preset(state, actions);
                        }
                    });
                });
            });

        ui.add_enabled_ui(state.tone_enabled, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_md);

            // Row 1: Bass & Treble Gain
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);

                // Card 1: Bass Shelf
                render_slider_card(
                    ui,
                    card_w,
                    "Bass Shelf",
                    &crate::components::info_box::INFO_BASS_SHELF,
                    &mut state.bass_shelf_db,
                    tone_range.clone(),
                    0.0,
                    min_lbl,
                    "0dB",
                    max_lbl,
                    |v| format!("{:+.1} dB", v),
                    |v| actions.bass_shelf_changed = Some(v),
                    theme,
                );

                // Card 2: Treble Shelf
                if two_col {
                    render_slider_card(
                        ui,
                        card_w,
                        "Treble Shelf",
                        &crate::components::info_box::INFO_TREBLE_SHELF,
                        &mut state.treble_shelf_db,
                        tone_range.clone(),
                        0.0,
                        min_lbl,
                        "0dB",
                        max_lbl,
                        |v| format!("{:+.1} dB", v),
                        |v| actions.treble_shelf_changed = Some(v),
                        theme,
                    );
                }
            });

            if !two_col {
                render_slider_card(
                    ui,
                    card_w,
                    "Treble Shelf",
                    &crate::components::info_box::INFO_TREBLE_SHELF,
                    &mut state.treble_shelf_db,
                    tone_range,
                    0.0,
                    min_lbl,
                    "0dB",
                    max_lbl,
                    |v| format!("{:+.1} dB", v),
                    |v| actions.treble_shelf_changed = Some(v),
                    theme,
                );
            }

            // Row 1b: Tunable Tone Corner Frequency & Q
            let mut tone_tuned = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);
                render_slider_card(
                    ui,
                    card_w,
                    &tr!("Bass Frequency"),
                    &crate::components::info_box::INFO_BASS_SHELF,
                    &mut state.bass_freq_hz,
                    20.0..=250.0,
                    100.0,
                    "20 Hz",
                    "100 Hz",
                    "250 Hz",
                    |v| format!("{v:.0} Hz"),
                    |_| tone_tuned = true,
                    theme,
                );
                if two_col {
                    render_slider_card(
                        ui,
                        card_w,
                        &tr!("Treble Frequency"),
                        &crate::components::info_box::INFO_TREBLE_SHELF,
                        &mut state.treble_freq_hz,
                        4000.0..=16000.0,
                        10_000.0,
                        "4 kHz",
                        "10 kHz",
                        "16 kHz",
                        |v| format!("{:.1} kHz", v / 1000.0),
                        |_| tone_tuned = true,
                        theme,
                    );
                }
            });
            if !two_col {
                render_slider_card(
                    ui,
                    card_w,
                    &tr!("Treble Frequency"),
                    &crate::components::info_box::INFO_TREBLE_SHELF,
                    &mut state.treble_freq_hz,
                    4000.0..=16000.0,
                    10_000.0,
                    "4 kHz",
                    "10 kHz",
                    "16 kHz",
                    |v| format!("{:.1} kHz", v / 1000.0),
                    |_| tone_tuned = true,
                    theme,
                );
            }

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);
                render_slider_card(
                    ui,
                    card_w,
                    &tr!("Bass Slope (Q)"),
                    &crate::components::info_box::INFO_BASS_SHELF,
                    &mut state.bass_q,
                    0.3..=2.0,
                    1.1,
                    "0.30",
                    "1.10",
                    "2.00",
                    |v| format!("Q {v:.2}"),
                    |_| tone_tuned = true,
                    theme,
                );
                if two_col {
                    render_slider_card(
                        ui,
                        card_w,
                        &tr!("Treble Slope (Q)"),
                        &crate::components::info_box::INFO_TREBLE_SHELF,
                        &mut state.treble_q,
                        0.3..=2.0,
                        std::f32::consts::FRAC_1_SQRT_2,
                        "0.30",
                        "0.71",
                        "2.00",
                        |v| format!("Q {v:.2}"),
                        |_| tone_tuned = true,
                        theme,
                    );
                }
            });
            if !two_col {
                render_slider_card(
                    ui,
                    card_w,
                    &tr!("Treble Slope (Q)"),
                    &crate::components::info_box::INFO_TREBLE_SHELF,
                    &mut state.treble_q,
                    0.3..=2.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                    "0.30",
                    "0.71",
                    "2.00",
                    |v| format!("Q {v:.2}"),
                    |_| tone_tuned = true,
                    theme,
                );
            }
            if tone_tuned {
                actions.tone_config_changed = true;
            }
        });

        // Row 2: Stereo Width & Balance
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);

            // Card 3: Stereo Width (0% to 200%)
            render_slider_card(
                ui,
                card_w,
                "Stereo Width",
                &crate::components::info_box::INFO_STEREO_WIDTH,
                &mut state.stereo_width,
                0.0..=2.0,
                1.0,
                "0 %",
                "100 %",
                "200 %",
                |v| format!("{:.0} %", v * 100.0),
                |v| actions.stereo_width_changed = Some(v),
                theme,
            );

            // Card 4: Balance (-1.00 to +1.00)
            if two_col {
                render_slider_card(
                    ui,
                    card_w,
                    "Balance",
                    &crate::components::info_box::INFO_BALANCE,
                    &mut state.balance,
                    -1.0..=1.0,
                    0.0,
                    "Left",
                    "Center",
                    "Right",
                    |v| {
                        if v.abs() < 0.01 {
                            "Center (0.00)".to_string()
                        } else if v < 0.0 {
                            format!("L {:.2}", -v)
                        } else {
                            format!("R {:.2}", v)
                        }
                    },
                    |v| actions.balance_changed = Some(v),
                    theme,
                );
            }
        });

        if !two_col {
            render_slider_card(
                ui,
                card_w,
                "Balance",
                &crate::components::info_box::INFO_BALANCE,
                &mut state.balance,
                -1.0..=1.0,
                0.0,
                "Left",
                "Center",
                "Right",
                |v| {
                    if v.abs() < 0.01 {
                        "Center (0.00)".to_string()
                    } else if v < 0.0 {
                        format!("L {:.2}", -v)
                    } else {
                        format!("R {:.2}", v)
                    }
                },
                |v| actions.balance_changed = Some(v),
                theme,
            );
        }

        // ── Bass Enhancer ─────────────────────────────────────────────────────
        // Psychoacoustic missing-fundamental processing: adds generated
        // harmonics in the 80–140 Hz region so a small transducer reproduces
        // the pitch of sub-bass without cone excursion. Opt-in.
        let bass_title = tr!("Bass Enhancer").to_string();
        egui::Frame::NONE
            .fill(theme.bg_card_hover)
            .stroke(Stroke::new(1.0, theme.border_card))
            .corner_radius(CornerRadius::same(theme.radius_lg))
            .inner_margin(Margin::symmetric(
                theme.space_2xl as i8,
                theme.space_lg as i8,
            ))
            .show(ui, |ui| {
                ui.set_width(avail_w - 28.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
                        ui.label(
                            egui::RichText::new(tr!("Bass Enhancer"))
                                .font(crate::theme::font(13.5))
                                .strong()
                                .color(theme.text_primary),
                        );
                        crate::components::info_box::render_info_icon_button(
                            ui,
                            &bass_title,
                            &crate::components::info_box::INFO_BASS_ENHANCER,
                            theme,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if custom_toggle_switch(
                                ui,
                                &mut state.bass_enhancer_enabled,
                                &tr!("Bass Enhancer"),
                                theme,
                            ) {
                                actions.bass_enhancer_changed = true;
                            }
                        });
                    });
                });
            });

        ui.add_space(theme.space_xs);

        let bass_card_w = if two_col { card_w } else { avail_w };
        let mut bass_changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);
            render_slider_card(
                ui,
                bass_card_w,
                &tr!("Crossover Frequency"),
                &crate::components::info_box::INFO_BASS_ENHANCER,
                &mut state.bass_enhancer_crossover_hz,
                40.0..=200.0,
                80.0,
                "40 Hz",
                "120 Hz",
                "200 Hz",
                |v| format!("{v:.0} Hz"),
                |_v| bass_changed = true,
                theme,
            );
            if two_col {
                render_slider_card(
                    ui,
                    bass_card_w,
                    &tr!("Subsonic Cut"),
                    &crate::components::info_box::INFO_BASS_ENHANCER,
                    &mut state.bass_enhancer_subsonic_cut_hz,
                    15.0..=50.0,
                    30.0,
                    "15 Hz",
                    "32 Hz",
                    "50 Hz",
                    |v| format!("{v:.0} Hz"),
                    |_v| bass_changed = true,
                    theme,
                );
            }
        });
        if !two_col {
            render_slider_card(
                ui,
                bass_card_w,
                &tr!("Subsonic Cut"),
                &crate::components::info_box::INFO_BASS_ENHANCER,
                &mut state.bass_enhancer_subsonic_cut_hz,
                15.0..=50.0,
                30.0,
                "15 Hz",
                "32 Hz",
                "50 Hz",
                |v| format!("{v:.0} Hz"),
                |_v| bass_changed = true,
                theme,
            );
        }

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_xl, 0.0);
            render_slider_card(
                ui,
                bass_card_w,
                &tr!("Drive"),
                &crate::components::info_box::INFO_BASS_ENHANCER,
                &mut state.bass_enhancer_drive,
                0.1..=8.0,
                1.5,
                "0.1",
                "1.5",
                "8.0",
                |v| format!("{v:.2}"),
                |_v| bass_changed = true,
                theme,
            );
            if two_col {
                render_slider_card(
                    ui,
                    bass_card_w,
                    &tr!("Harmonic Mix"),
                    &crate::components::info_box::INFO_BASS_ENHANCER,
                    &mut state.bass_enhancer_harmonics_mix,
                    0.0..=2.0,
                    0.35,
                    "0",
                    "0.5",
                    "2.0",
                    |v| format!("{v:.2}"),
                    |_v| bass_changed = true,
                    theme,
                );
            }
        });
        if !two_col {
            render_slider_card(
                ui,
                bass_card_w,
                &tr!("Harmonic Mix"),
                &crate::components::info_box::INFO_BASS_ENHANCER,
                &mut state.bass_enhancer_harmonics_mix,
                0.0..=2.0,
                0.35,
                "0",
                "0.5",
                "2.0",
                |v| format!("{v:.2}"),
                |_v| bass_changed = true,
                theme,
            );
        }

        // Direct sub-bass passthrough, full width.
        render_slider_card(
            ui,
            avail_w,
            &tr!("Direct Sub Mix"),
            &crate::components::info_box::INFO_BASS_ENHANCER,
            &mut state.bass_enhancer_direct_sub_mix,
            0.0..=1.0,
            1.0,
            "0 %",
            "50 %",
            "100 %",
            |v| format!("{:.0} %", v * 100.0),
            |_v| bass_changed = true,
            theme,
        );

        if bass_changed {
            actions.bass_enhancer_changed = true;
        }

        // ── Bottom Controls: Preamp + Tab-Specific Reset ─────────────────────
        render_footer_controls(ui, state, actions, theme, EqTab::Tone);
    });
}
