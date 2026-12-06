//! Left column: the playlists list with rename/export/link actions.

use super::{PlaylistEditorActions, PlaylistEditorState};
use crate::theme::Theme;
use domain::models::{Playlist, Track};
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, Sense, Ui, Vec2};

pub(super) fn render_playlist_list(
    ui: &mut Ui,
    state: &mut PlaylistEditorState,
    playlists: &[Playlist],
    playlist_tracks: &[Track],
    theme: &Theme,
    actions: &mut PlaylistEditorActions,
    col_w: f32,
) {
    // ── Left Column: Playlists List ────────────────────────────────
    ui.allocate_ui_with_layout(
        Vec2::new(col_w, ui.available_height()),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        tr_args!("Playlists ({count})", "count" => playlists.len()),
                    )
                    .font(crate::theme::font(13.5))
                    .strong()
                    .color(theme.text_primary),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_export = state.selected.is_some() && !playlist_tracks.is_empty();
                    let btn = egui::Button::new(
                        egui::RichText::new(tr!("Export"))
                            .font(crate::theme::font(11.0))
                            .color(if can_export {
                                theme.text_secondary
                            } else {
                                theme.text_muted
                            }),
                    )
                    .fill(theme.bg_pill)
                    .corner_radius(CornerRadius::same(theme.radius_sm));

                    if ui
                        .add_enabled(can_export, btn)
                        .on_hover_text(tr_args!(
                            "Export selected playlist to .{extension}",
                            "extension" => state.export_format.extension()
                        ))
                        .clicked()
                    {
                        actions.export = Some(state.export_format);
                    }

                    egui::ComboBox::from_id_salt("playlist_export_format")
                        .selected_text(state.export_format.label())
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for format in library::PlaylistFormat::ALL {
                                ui.selectable_value(
                                    &mut state.export_format,
                                    format,
                                    format.label(),
                                );
                            }
                        });
                });
            });

            ui.add_space(4.0);

            if playlists.is_empty() {
                let empty_frame = egui::Frame::NONE
                    .fill(theme.bg_card)
                    .corner_radius(CornerRadius::same(theme.radius_lg))
                    .inner_margin(Margin::same(theme.space_2xl as i8));
                empty_frame.show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(tr!(
                            "No custom playlists yet.\nType a name above and click Create."
                        ))
                        .font(crate::theme::font(12.0))
                        .color(theme.text_muted),
                    );
                });
            }

            egui::ScrollArea::vertical()
                .id_salt("playlist_editor_list")
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 6.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);
                    for pl in playlists {
                        let is_sel = state.selected == Some(pl.id);

                        if state.rename_id == Some(pl.id) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(theme.space_xs, 0.0);
                                let edit = egui::TextEdit::singleline(&mut state.rename_buf)
                                    .desired_width(ui.available_width() - 56.0);
                                ui.add(edit);
                                if ui.small_button(tr!(Msg::S091D3D07B5B3076F)).clicked() {
                                    let name = state.rename_buf.trim().to_string();
                                    if !name.is_empty() {
                                        actions.rename = Some((pl.id, name));
                                    }
                                    state.rename_id = None;
                                }
                                if ui.small_button(tr!(Msg::S2CEB11BE2290BB1B)).clicked() {
                                    state.rename_id = None;
                                }
                            });
                            continue;
                        }

                        let (row_rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 34.0),
                            egui::Sense::click(),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                tr_args!("Playlist: {name}", "name" => &pl.name),
                            )
                        });
                        let is_hovered = resp.hovered();

                        let rename_rect = egui::Rect::from_center_size(
                            egui::Pos2::new(row_rect.max.x - 36.0, row_rect.center().y),
                            Vec2::new(24.0, 24.0),
                        );
                        let del_rect = egui::Rect::from_center_size(
                            egui::Pos2::new(row_rect.max.x - 12.0, row_rect.center().y),
                            Vec2::new(24.0, 24.0),
                        );
                        let rename_resp = ui
                            .interact(
                                rename_rect,
                                ui.make_persistent_id(format!("ren_{}", pl.id)),
                                Sense::click(),
                            )
                            .on_hover_text(tr!(Msg::SE38CA9949A0FDDA7));
                        let del_resp = ui
                            .interact(
                                del_rect,
                                ui.make_persistent_id(format!("del_{}", pl.id)),
                                Sense::click(),
                            )
                            .on_hover_text(tr!(Msg::SAD9F16B467D53F18));
                        rename_resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                tr_args!("Rename playlist {name}", "name" => &pl.name),
                            )
                        });
                        del_resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                tr_args!("Delete playlist {name}", "name" => &pl.name),
                            )
                        });

                        if del_resp.clicked() {
                            actions.delete = Some(pl.id);
                        } else if rename_resp.clicked() {
                            state.rename_id = Some(pl.id);
                            state.rename_buf = pl.name.clone();
                        } else if resp.clicked() {
                            state.selected = Some(pl.id);
                            state.search.clear();
                            state.search_cache.clear();
                            actions.select_changed = Some(pl.id);
                        }

                        let p = ui.painter_at(row_rect);
                        let bg = if is_sel {
                            theme.accent
                        } else if is_hovered {
                            theme.bg_card_hover
                        } else {
                            theme.bg_card
                        };
                        p.rect_filled(row_rect, CornerRadius::same(theme.radius_md), bg);

                        // Playlist icon
                        let icon_r = Rect::from_center_size(
                            Pos2::new(row_rect.min.x + 14.0, row_rect.center().y),
                            Vec2::new(12.0, 12.0),
                        );
                        crate::components::icons::draw_list_icon(
                            ui,
                            icon_r,
                            if is_sel {
                                Color32::WHITE
                            } else {
                                theme.accent_warm
                            },
                        );

                        // Name
                        let text_col = if is_sel {
                            Color32::WHITE
                        } else {
                            theme.text_primary
                        };
                        let max_name_w = (row_rect.width() - 32.0 - 58.0).max(30.0);
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            pl.name.clone(),
                            crate::theme::font(12.5),
                            text_col,
                        );
                        job.wrap.max_width = max_name_w;
                        job.wrap.overflow_character = Some('…');
                        let galley = p.layout_job(job);
                        p.galley(
                            Pos2::new(
                                row_rect.min.x + 28.0,
                                row_rect.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            text_col,
                        );

                        // Count
                        let count_col = if is_sel {
                            theme.text_secondary
                        } else {
                            theme.text_muted
                        };
                        p.text(
                            egui::Pos2::new(row_rect.max.x - 44.0, row_rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{}", pl.track_count),
                            crate::theme::font(11.0),
                            count_col,
                        );

                        // Action icons
                        if is_hovered || is_sel {
                            crate::components::icons::draw_more_menu(
                                ui,
                                rename_rect,
                                if rename_resp.hovered() {
                                    theme.accent_warm
                                } else {
                                    theme.text_muted
                                },
                            );
                            crate::components::icons::draw_trash(
                                ui,
                                del_rect,
                                if del_resp.hovered() {
                                    theme.accent_warm
                                } else {
                                    theme.text_muted
                                },
                            );
                        }
                    }
                });
        },
    );
}
