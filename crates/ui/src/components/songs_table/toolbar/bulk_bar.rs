//! The multi-selection action strip.

use super::super::SongsTableAction;
use crate::theme::Theme;
use domain::models::Playlist;
use eframe::egui::{self, CornerRadius, Stroke, Ui, Vec2};

/// The context-sensitive action strip shown while tracks are multi-selected.
pub(crate) fn render_bulk_bar(
    ui: &mut Ui,
    count: usize,
    playlists: &[Playlist],
    theme: &Theme,
    action: &mut SongsTableAction,
) {
    egui::Frame::NONE
        .fill(theme.bg_card)
        .corner_radius(CornerRadius::same(theme.radius_md))
        .stroke(Stroke::new(1.0_f32, theme.info))
        .inner_margin(egui::Margin {
            left: 10,
            right: 10,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);
                ui.label(
                    egui::RichText::new(format!("{count} selected"))
                        .font(crate::theme::font(12.5))
                        .strong()
                        .color(theme.info),
                );
                ui.add_space(4.0);

                if ui
                    .button(egui::RichText::new(tr!("Play")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.play_selected = true;
                }
                if ui
                    .button(egui::RichText::new(tr!("Play Next")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.queue_next_selected = true;
                }
                if ui
                    .button(egui::RichText::new(tr!("Add to Queue")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.add_selected_to_queue = true;
                }
                if ui
                    .button(egui::RichText::new(tr!("Favorite")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.favorite_selected = true;
                }
                ui.menu_button(
                    egui::RichText::new(tr!("Rate")).font(crate::theme::font(12.0)),
                    |ui| {
                        for stars in 1..=5u8 {
                            let label = match stars {
                                1 => "1 star".to_string(),
                                _ => format!("{stars} stars"),
                            };
                            if ui.button(label).clicked() {
                                action.rate_selected = Some(stars);
                                ui.close();
                            }
                        }
                        if ui.button(tr!(Msg::SDA396F7DB3F6E8D7)).clicked() {
                            action.rate_selected = Some(0);
                            ui.close();
                        }
                    },
                );
                if ui
                    .button(egui::RichText::new(tr!("Organize")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.organize_selected = true;
                }
                if ui
                    .button(egui::RichText::new(tr!("Auto-Tag")).font(crate::theme::font(12.0)))
                    .clicked()
                {
                    action.autotag_selected = true;
                }
                if ui
                    .button(
                        egui::RichText::new(tr!("Fetch Artwork")).font(crate::theme::font(12.0)),
                    )
                    .clicked()
                {
                    action.fetch_artwork_selected = true;
                }
                if !playlists.is_empty() {
                    ui.menu_button(
                        egui::RichText::new(tr!("Add to Playlist")).font(crate::theme::font(12.0)),
                        |ui| {
                            for pl in playlists {
                                if ui.button(&pl.name).clicked() {
                                    action.add_selected_to_playlist = Some(pl.id);
                                    ui.close();
                                }
                            }
                        },
                    );
                }
                if ui
                    .button(
                        egui::RichText::new(tr!("Remove"))
                            .font(crate::theme::font(12.0))
                            .color(theme.destructive),
                    )
                    .clicked()
                {
                    action.remove_selected = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(egui::RichText::new(tr!("Clear")).font(crate::theme::font(12.0)))
                        .clicked()
                    {
                        action.clear_selection = true;
                    }
                });
            });
        });
}
