//! The NOW PLAYING tag row: properties menu and favourite toggle.

use super::{control_feedback, NowPlayingCard, NowPlayingEvents};
use eframe::egui::{self, Sense, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_header_row(
        &self,
        ui: &mut Ui,
        events: &mut NowPlayingEvents,
        dense: bool,
    ) {
        // Row: "NOW PLAYING" tag + Heart & Menu (matching mockup)
        ui.horizontal(|ui| {
            if !dense {
                ui.label(
                    egui::RichText::new(tr!("NOW PLAYING"))
                        .font(crate::theme::font(12.0))
                        .strong()
                        .color(self.theme.text_secondary),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(self.theme.space_xl, 0.0);

                if self.format_str.is_none() {
                    return;
                }
                // Menu button - opens Track Properties
                let (menu_rect, menu_resp) =
                    ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                let menu_col = if menu_resp.hovered() {
                    self.theme.text_primary
                } else {
                    self.theme.text_secondary
                };
                crate::components::icons::draw_more_menu(ui, menu_rect, menu_col);
                control_feedback(ui, &menu_resp, menu_rect.expand(2.0), self.theme);
                menu_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        "Track details and properties",
                    )
                });
                if menu_resp
                    .on_hover_text(tr!(Msg::S12AFDC22AEAD3E05))
                    .clicked()
                {
                    events.open_properties = true;
                }

                // Heart favorite toggle
                let (heart_rect, heart_resp) =
                    ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                let heart_color = if self.is_favorite {
                    self.theme.accent_warm
                } else {
                    self.theme.text_secondary
                };
                crate::components::icons::draw_heart(ui, heart_rect, heart_color, self.is_favorite);
                let _ = heart_resp.clone().on_hover_text(if self.is_favorite {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                });

                control_feedback(ui, &heart_resp, heart_rect.expand(2.0), self.theme);
                heart_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        if self.is_favorite {
                            "Remove from favorites"
                        } else {
                            "Add to favorites"
                        },
                    )
                });
                if heart_resp.clicked() {
                    events.toggle_favorite = true;
                }
            });
        });
    }
}
