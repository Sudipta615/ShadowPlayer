//! The main menu bar and search/title row above the center column.

use super::super::PlaybackView;
use super::super::*;

impl ShadowPlayerApp {
    pub(super) fn render_topbar_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        window_w: f32,
        playback: &PlaybackView<'_>,
        is_help_view: bool,
        show_right_panel: bool,
    ) {
        // Main menu bar: the discoverable surface over the search
        // row. The command palette mirrors the same actions.
        let menu_state = crate::components::topbar::MenuBarState {
            is_playing: playback.is_playing,
            shuffle: self.coordinator.is_shuffle(),
            repeat_on: self.coordinator.repeat_mode() != domain::models::RepeatModeChoice::Off,
            muted: self.app_state.is_muted,
            bit_perfect: self.session.bit_perfect(),
            queue_panel_visible: if window_w >= 1100.0 {
                self.app_state.right_panel_visible
            } else {
                self.app_state.right_overlay_open
            },
            mini_player: self.app_state.mini_player,
            is_light: self.theme.is_light,
        };
        if let Some(menu_action) =
            crate::components::topbar::render_menu_bar(ui, &self.theme, &menu_state)
        {
            self.handle_menu_action(menu_action, ctx, window_w);
        }

        // Top bar: search plus queue/theme/mini actions. On
        // Settings and Help the search is replaced by the
        // page title, but the actions stay reachable.
        if !is_help_view && self.app_state.active_nav != NavItem::Settings {
            let mut search_buf = self.app_state.search_query.clone();
            let mut search_changed = false;
            ui.horizontal(|ui| {
                let total_w = ui.available_width();
                let search_w = total_w.min(500.0);

                if !show_right_panel {
                    let actions_w = 34.0 * 2.0 + 8.0;
                    let search_pad = ((total_w - actions_w - search_w) * 0.5).max(0.0);
                    ui.add_space(search_pad);
                    ui.allocate_ui_with_layout(
                        Vec2::new(search_w, 38.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            search_changed = crate::components::topbar::render_search_input(
                                ui,
                                &mut search_buf,
                                &self.theme,
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_topbar_actions(ui, window_w, true);
                    });
                } else {
                    let pad = ((total_w - search_w) * 0.5).max(0.0);
                    ui.add_space(pad);
                    ui.allocate_ui_with_layout(
                        Vec2::new(search_w, 38.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            search_changed = crate::components::topbar::render_search_input(
                                ui,
                                &mut search_buf,
                                &self.theme,
                            );
                        },
                    );
                }
            });
            if search_changed {
                self.app_state.search_query = search_buf;
                self.refresh_view();
            }
            // The `/` and `Ctrl+F` shortcuts park the caret in the
            // search field. The focus has to be requested after the
            // field has been laid out, otherwise egui has no widget
            // with that id to focus yet.
            if self.app_state.focus_search {
                self.app_state.focus_search = false;
                ctx.memory_mut(|m| m.request_focus(crate::components::topbar::search_input_id()));
            }
        } else {
            let title = if is_help_view {
                "Help & Feedback"
            } else {
                "Settings"
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(crate::theme::font(18.0))
                        .strong()
                        .color(self.theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.render_topbar_actions(ui, window_w, false);

                    // The engine's state belongs with the page's
                    // title, not in a second heading row below it.
                    // Right-to-left reads back to front, so these
                    // land to the left of the actions.
                    if !is_help_view {
                        let bit_perfect = self.dsp_state.settings_tab.bit_perfect;
                        crate::components::page::status_pill(
                            ui,
                            &self.theme,
                            if bit_perfect {
                                "Bit-Perfect"
                            } else {
                                "DSP Active"
                            },
                            if bit_perfect {
                                self.theme.bit_perfect_green
                            } else {
                                self.theme.accent_highlight
                            },
                            if bit_perfect {
                                self.theme.bit_perfect_green
                            } else {
                                self.theme.text_secondary
                            },
                        );
                        crate::components::page::status_pill(
                            ui,
                            &self.theme,
                            &format!("Engine {}", audio_session::engine::VERSION),
                            self.theme.accent_warm,
                            self.theme.text_secondary,
                        );
                        let active_zone_name = self
                            .zone_coordinator
                            .active_zone()
                            .map(|z| z.config.name.as_str())
                            .unwrap_or("Main Zone");
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(active_zone_name)
                                        .size(11.0)
                                        .color(self.theme.accent),
                                )
                                .fill(self.theme.accent.linear_multiply(0.12))
                                .stroke(egui::Stroke::new(1.0, self.theme.accent))
                                .corner_radius(egui::CornerRadius::same(self.theme.radius_sm)),
                            )
                            .on_hover_text(tr!("Active Audio Zone — click to open Multi-Room Hub"))
                            .clicked()
                        {
                            self.app_state.zone_manager_modal.is_open = true;
                        }
                    }
                });
            });
        }
    }
}
