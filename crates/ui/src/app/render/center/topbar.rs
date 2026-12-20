//! The main menu bar and search/title row above the center column.

use super::super::PlaybackView;
use super::super::*;

impl ShadowPlayerApp {
    pub(super) fn render_topbar_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        window_w: f32,
        _playback: &PlaybackView<'_>,
        is_help_view: bool,
        show_right_panel: bool,
    ) {
        // Top bar: search plus queue/theme/mini actions. On
        // Settings and Help the search is replaced by the
        // page title, but the actions stay reachable.
        if !is_help_view && self.app_state.shell.active_nav != NavItem::Settings {
            let mut search_buf = self.app_state.library.search_query.clone();
            let mut search_changed = false;
            ui.horizontal(|ui| {
                let total_w = ui.available_width();
                let actions_w = if show_right_panel {
                    0.0
                } else {
                    34.0 * 2.0 + 8.0
                };
                let avail_search = (total_w - actions_w).max(120.0);
                let search_w = (avail_search * 0.68)
                    .clamp(540.0, crate::components::search_field::SEARCH_MAX_WIDTH)
                    .min(avail_search);

                if !show_right_panel {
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
                self.app_state.library.search_query = search_buf;
                self.refresh_view();
            }
            // The `/` and `Ctrl+F` shortcuts park the caret in the
            // search field. The focus has to be requested after the
            // field has been laid out, otherwise egui has no widget
            // with that id to focus yet.
            if self.app_state.library.focus_search {
                self.app_state.library.focus_search = false;
                ctx.memory_mut(|m| m.request_focus(crate::components::topbar::search_input_id()));
            }
        } else {
            let title = if is_help_view {
                "Help & Feedback"
            } else {
                "Settings"
            };
            ui.horizontal(|ui| {
                if is_help_view {
                    let title_width = ui
                        .painter()
                        .layout_no_wrap(
                            title.to_owned(),
                            crate::theme::font(18.0),
                            self.theme.text_primary,
                        )
                        .size()
                        .x;
                    ui.add_space(((ui.available_width() - title_width) * 0.5).max(0.0));
                }
                ui.label(
                    egui::RichText::new(title)
                        .font(crate::theme::font(18.0))
                        .strong()
                        .color(self.theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.render_topbar_actions(ui, window_w, false);
                    if is_help_view {
                        ui.hyperlink_to(
                            tr!("Feedback on GitHub"),
                            format!(
                                "https://github.com/{}/issues",
                                media_tools::update::DEFAULT_REPOSITORY
                            ),
                        );
                    }
                    // The engine's state belongs with the page's
                    // title, not in a second heading row below it.
                    // Right-to-left reads back to front, so these
                    // land to the left of the actions.
                    if !is_help_view {
                        let bit_perfect = self.session.bit_perfect();
                        crate::components::page::status_pill(
                            ui,
                            &self.theme,
                            if bit_perfect {
                                "Bit-Perfect"
                            } else if self.dsp_state.is_pure_direct() {
                                "Pure Direct"
                            } else if self.dsp_state.settings_tab.bit_perfect {
                                "Unverified"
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
                            self.app_state.modals.zone_manager_modal.is_open = true;
                        }
                    }
                });
            });
        }
    }
}
