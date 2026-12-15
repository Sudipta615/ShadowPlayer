//! CLAP plugin insert: what is loaded, and the way into its rack.

use crate::components::glyph_button;
use crate::components::settings_tab::widgets::{
    card_header, pill_btn, setting_card, setting_item, setting_item_toggle,
};
use crate::components::settings_tab::{SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self};

/// The CLAP plugin insert: what is loaded, and the way into its rack.
pub(super) fn render_clap_plugin_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_puzzle,
            tr!("CLAP Plugin Insert"),
            tr!("Host a standard CLAP audio plugin as the master insert, driven from its own rack"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Hosted Plugin"),
            tr!("A plugin's own editor opens as a floating native window; the rack also exposes every parameter and named presets"),
            theme,
            |ui| {
                ui.label(
                    egui::RichText::new(state.clap.status_line())
                        .font(crate::theme::font(11.5))
                        .color(if state.clap.error.is_some() {
                            theme.destructive
                        } else if state.clap.loaded {
                            theme.text_primary
                        } else {
                            theme.text_secondary
                        }),
                );
            },
        );

        setting_item(
            ui,
            tr!("Plugin Rack"),
            tr!("Parameters, host bypass, and named presets that capture the plugin's own state"),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!(Msg::S3C7D232062305680), true, theme))
                    .clicked()
                {
                    actions.clap_open_rack = true;
                }
                if ui
                    .add(pill_btn(tr!(Msg::S6B56819702CBBA69), false, theme))
                    .clicked()
                {
                    actions.clap_choose_library = true;
                }
                if state.clap.loaded
                    && ui
                        .add(pill_btn(tr!(Msg::S5D3714BC882DF1B2), false, theme))
                        .clicked()
                {
                    actions.clap_unload = true;
                }
            },
        );
    });

    // Card: Matrix FIR routing (multichannel only).
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            tr!("Matrix FIR Routing"),
            tr!("Sparse per-route convolution for multichannel systems: send a source channel through a measured impulse response into a destination channel. Multichannel only; stereo playback uses the balance and crossfeed stages."),
            None,
            theme,
        );

        let toggle_changed = setting_item_toggle(
            ui,
            tr!("Matrix FIR Routing"),
            tr!("Enable the multichannel routing stage. Each route convolves its source with a mono (or first-channel) IR and sums the result into the destination. The partition block adds latency, reported by the engine."),
            theme,
            &mut state.channel_routing.enabled,
        );
        let mut routing_changed = toggle_changed;

        setting_item(
            ui,
            tr!("FIR Routes"),
            tr!("One row per route. Source and destination are zero-based channel indices. Gain and delay are applied to the source before convolution. An empty IR path leaves the route inactive."),
            theme,
            |ui| {
                let mut remove = None;
                ui.vertical(|ui| {
                    if state.channel_routing.fir_routes.is_empty() {
                        ui.label(
                            egui::RichText::new(tr!("No FIR routes loaded"))
                                .font(crate::theme::font(11.0))
                                .color(theme.text_dim),
                        );
                    }
                    for (index, route) in
                        state.channel_routing.fir_routes.iter_mut().enumerate()
                    {
                        let mut row_changed = false;
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{}", index + 1))
                                    .font(crate::theme::font(10.5))
                                    .color(theme.text_dim),
                            );
                            ui.label(
                                egui::RichText::new(tr!("from"))
                                    .font(crate::theme::font(10.5))
                                    .color(theme.text_muted),
                            );
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut route.source)
                                        .range(0..=audio_session::engine::buffer::MAX_CHANNELS - 1),
                                )
                                .changed();
                            ui.label(
                                egui::RichText::new(tr!("to"))
                                    .font(crate::theme::font(10.5))
                                    .color(theme.text_muted),
                            );
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut route.destination)
                                        .range(0..=audio_session::engine::buffer::MAX_CHANNELS - 1),
                                )
                                .changed();
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut route.gain_db)
                                        .range(-60.0..=12.0)
                                        .speed(0.1)
                                        .suffix(" dB"),
                                )
                                .changed();
                            row_changed |= ui
                                .add(
                                    egui::DragValue::new(&mut route.delay_ms)
                                        .range(0.0..=1000.0)
                                        .speed(0.05)
                                        .suffix(" ms"),
                                )
                                .changed();
                            if glyph_button::small_button(ui, "×", tr!("Remove")).clicked() {
                                remove = Some(index);
                            }
                        });
                        let mut path = route.ir_path.clone().unwrap_or_default();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut path)
                                    .hint_text(tr!("Impulse response WAV/FLAC path"))
                                    .desired_width(f32::INFINITY)
                                    .font(crate::theme::font(10.5)),
                            )
                            .changed()
                        {
                            route.ir_path = if path.trim().is_empty() {
                                None
                            } else {
                                Some(path.trim().to_string())
                            };
                            row_changed = true;
                        }
                        routing_changed |= row_changed;
                    }
                });
                if let Some(index) = remove {
                    state.channel_routing.fir_routes.remove(index);
                    routing_changed = true;
                }
            },
        );

        setting_item(
            ui,
            tr!("Add FIR Route"),
            tr!("Add another sparse convolution route. The engine accepts at most 16 routes and IRs up to 262,144 samples."),
            theme,
            |ui| {
                let full =
                    state.channel_routing.fir_routes.len() >= audio_session::engine::dsp::channel_trim::MAX_MATRIX_FIR_ROUTES;
                if ui
                    .add_enabled(!full, pill_btn(tr!("Add Route"), false, theme))
                    .clicked()
                {
                    state
                        .channel_routing
                        .fir_routes
                        .push(audio_session::engine::config::MatrixFirRouteConfig::default());
                    state.channel_routing.enabled = true;
                    routing_changed = true;
                }
            },
        );

        if routing_changed {
            actions.channel_routing_changed = Some(state.channel_routing.clone());
        }
    });
}
