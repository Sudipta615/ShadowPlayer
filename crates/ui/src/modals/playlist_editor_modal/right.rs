//! Right column: selected playlist contents and add-songs search.

use super::{PlaylistEditorActions, PlaylistEditorState, MAX_SEARCH_RESULTS};
use crate::theme::Theme;
use domain::models::{Playlist, Track};
use eframe::egui::{self, Color32, CornerRadius, Margin, Sense, Ui, Vec2};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_contents(
    ui: &mut Ui,
    state: &mut PlaylistEditorState,
    playlists: &[Playlist],
    library_tracks: &[Track],
    playlist_tracks: &[Track],
    theme: &Theme,
    actions: &mut PlaylistEditorActions,
    search_index: &search::SearchIndex,
) {
    // ── Right Column: Selected Playlist Tracks & Add Songs ─────────
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ui.available_height()),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            let Some(selected_id) = state.selected else {
                let empty_card = egui::Frame::NONE
                    .fill(theme.bg_card)
                    .corner_radius(CornerRadius::same(theme.radius_lg))
                    .inner_margin(Margin::same(theme.space_5xl as i8));
                empty_card.show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        let (ic_rect, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), Sense::hover());
                        crate::components::icons::draw_list_icon(ui, ic_rect, theme.accent);
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(tr!("No Playlist Selected"))
                                .font(crate::theme::font(15.0))
                                .strong()
                                .color(theme.text_primary),
                        );
                        ui.label(
                            egui::RichText::new(tr!("Select a playlist from the left, or create a new one above to add songs."))
                                .font(crate::theme::font(12.0))
                                .color(theme.text_muted),
                        );
                        ui.add_space(20.0);
                    });
                });
                return;
            };

            let sel_name = playlists
                .iter()
                .find(|p| p.id == selected_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Playlist".into());

            // Header for active playlist
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr_args!("Playlist: {name}", "name" => &sel_name))
                        .font(crate::theme::font(15.0))
                        .strong()
                        .color(theme.accent),
                );
                ui.label(
                    egui::RichText::new(tr_args!(
                        "• {count}",
                        "count" => crate::components::count_label(
                            playlist_tracks.len(),
                            &tr!("song"),
                            &tr!("songs")
                        )
                    ))
                        .font(crate::theme::font(12.0))
                        .color(theme.text_muted),
                );
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let linkable = playlists
                            .iter()
                            .find(|p| Some(p.id) == state.link_target);
                        egui::ComboBox::from_id_salt("playlist_link_target")
                            .selected_text(
                                linkable.map(|p| p.name.as_str()).unwrap_or("Link…"),
                            )
                            .width(130.0)
                            .show_ui(ui, |ui| {
                                for p in playlists.iter().filter(|p| p.id != selected_id)
                                {
                                    ui.selectable_value(
                                        &mut state.link_target,
                                        Some(p.id),
                                        &p.name,
                                    );
                                }
                            });
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(tr!("Link"))
                                        .font(crate::theme::font(11.0)),
                                )
                                .fill(theme.bg_pill)
                                .corner_radius(CornerRadius::same(theme.radius_sm)),
                            )
                            .on_hover_text(
                                tr!(Msg::S14259279BC61EDA3),
                            )
                            .clicked()
                        {
                            if let Some(target) = state.link_target {
                                actions.link_playlist = Some((selected_id, target));
                            }
                        }
                    },
                );
            });

            ui.add_space(2.0);

            // Section 1: Current tracks in playlist
            ui.label(
                egui::RichText::new(tr!("Tracks in Playlist"))
                    .font(crate::theme::font(12.0))
                    .strong()
                    .color(theme.text_secondary),
            );

            if playlist_tracks.is_empty() {
                ui.label(
                    egui::RichText::new(tr!("Playlist is empty — search and add tracks below."))
                        .font(crate::theme::font(11.5))
                        .color(theme.text_muted),
                );
            } else {
                // Virtualized: a long playlist must not build a widget
                // per track per frame. Rows are a fixed 24px tall.
                egui::ScrollArea::vertical()
                    .id_salt("playlist_editor_tracks")
                    .auto_shrink([false, false])
                    .max_height(150.0)
                    .show_rows(ui, 24.0, playlist_tracks.len(), |ui, row_range| {
                        for idx in row_range {
                            let t = &playlist_tracks[idx];
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);

                            let (up_r, up_resp) = ui.allocate_exact_size(
                                Vec2::new(24.0, 24.0),
                                Sense::click(),
                            );
                            up_resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    idx > 0,
                                    tr!("Move up in the playlist"),
                                )
                            });
                            let up_col = if idx > 0 && up_resp.hovered() {
                                theme.accent_highlight
                            } else if idx > 0 {
                                theme.text_muted
                            } else {
                                theme.text_dim
                            };
                            ui.painter().text(
                                up_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "↑",
                                crate::theme::font(12.0),
                                up_col,
                            );
                            if idx > 0
                                && up_resp.on_hover_text(tr!(Msg::S4EA0F21FC2A338A1)).clicked()
                            {
                                actions.move_track =
                                    Some((selected_id, idx, idx - 1));
                            }

                            let (down_r, down_resp) = ui.allocate_exact_size(
                                Vec2::new(24.0, 24.0),
                                Sense::click(),
                            );
                            down_resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    idx + 1 < playlist_tracks.len(),
                                    tr!("Move down in the playlist"),
                                )
                            });
                            let can_down = idx + 1 < playlist_tracks.len();
                            let down_col = if can_down && down_resp.hovered() {
                                theme.accent_highlight
                            } else if can_down {
                                theme.text_muted
                            } else {
                                theme.text_dim
                            };
                            ui.painter().text(
                                down_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "↓",
                                crate::theme::font(12.0),
                                down_col,
                            );
                            if can_down
                                && down_resp.on_hover_text(tr!(Msg::SB233557012DCB328)).clicked()
                            {
                                actions.move_track =
                                    Some((selected_id, idx, idx + 1));
                            }

                            let (del_r, del_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
                            del_resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    true,
                                    tr_args!("Remove {title} from the playlist", "title" => &t.title),
                                )
                            });
                            let del_col = if del_resp.hovered() { theme.accent_warm } else { theme.text_muted };
                            crate::components::icons::draw_window_close(ui, del_r, del_col);
                            if del_resp.on_hover_text(tr!(Msg::S421807CFDA51587F)).clicked() {
                                actions.remove_track = Some((selected_id, t.id));
                            }

                            ui.label(
                                egui::RichText::new(format!("{}.", idx + 1))
                                    .font(crate::theme::font(11.0))
                                    .color(theme.text_muted),
                            );

                            ui.label(
                                egui::RichText::new(&t.title)
                                    .font(crate::theme::font(12.0))
                                    .color(theme.text_primary),
                            );

                            ui.label(
                                egui::RichText::new(format!("— {}", t.artist))
                                    .font(crate::theme::font(11.5))
                                    .color(theme.text_muted),
                            );
                        });
                        }
                    });
            }

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);

            // Section 2: Add songs from library
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Add Tracks from Library"))
                        .font(crate::theme::font(12.5))
                        .strong()
                        .color(theme.text_primary),
                );
                ui.label(
                    egui::RichText::new(tr_args!(
                        "({count} total)",
                        "count" => crate::components::count_label(
                            library_tracks.len(),
                            &tr!("song"),
                            &tr!("songs")
                        )
                    ))
                        .font(crate::theme::font(11.0))
                        .color(theme.text_muted),
                );
            });

            crate::components::search_field::search_field_with_width(
                ui,
                &mut state.search,
                tr!(Msg::S4B808A03176E6A3B),
                theme,
                f32::INFINITY,
            );

            // Recompute matches only when search text changes,
            // through the same indexed, folded, ranked search
            // the main window uses — previously this box
            // hand-rolled a lowercase substring scan that
            // disagreed with the library search on every
            // accented or multi-word query.
            if state.search != state.search_cache {
                state.search_cache = state.search.clone();
                if state.search.trim().is_empty() {
                    state.results =
                        library_tracks.iter().take(16).cloned().collect();
                } else {
                    state.results = search_index
                        .search(&state.search, &[], MAX_SEARCH_RESULTS)
                        .tracks;
                }
            }

            egui::ScrollArea::vertical()
                .id_salt("playlist_editor_search")
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 4.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);
                    for t in &state.results {
                        let already_in = playlist_tracks.iter().any(|pt| pt.id == t.id);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);

                            let add_btn = egui::Button::new(
                                egui::RichText::new(if already_in { "✓ Added" } else { "+ Add" })
                                    .font(crate::theme::font(11.0))
                                    .color(if already_in { theme.accent } else { Color32::WHITE }),
                            )
                            .fill(if already_in { theme.bg_pill } else { theme.accent })
                            .corner_radius(CornerRadius::same(theme.radius_sm))
                            .min_size(Vec2::new(56.0, 22.0));

                            if ui.add(add_btn).on_hover_text(tr!(Msg::S9F237A4F8C8FA7CC)).clicked() {
                                actions.add_track = Some((selected_id, t.id));
                            }

                            ui.label(
                                egui::RichText::new(&t.title)
                                    .font(crate::theme::font(12.0))
                                    .color(theme.text_primary),
                            );

                            ui.label(
                                egui::RichText::new(format!("• {}", t.artist))
                                    .font(crate::theme::font(11.5))
                                    .color(theme.text_secondary),
                            );

                            if !t.album.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("({})", t.album))
                                        .font(crate::theme::font(11.0))
                                        .color(theme.text_muted),
                                );
                            }
                        });
                    }
                });
        },
    );
}
