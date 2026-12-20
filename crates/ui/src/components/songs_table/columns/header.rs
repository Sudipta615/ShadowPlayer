//! The column header row: drag separators, sort arrows, and clicks.

use super::super::prefs::{COL_RATING_W_MAX, COL_RATING_W_MIN};
use super::super::row::paint_checkbox;
use super::super::SongsTableAction;
use super::layout::{TableColumns, COL_FAV_W, COL_GAP, COL_NUM_W, COL_TIME_W};
use super::{preset::ColumnPreset, SongColumn};
use crate::theme::Theme;
use domain::ids::TrackId;
use domain::models::{SortField, SortOrder, Track};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashSet;

/// Draw the sort-direction arrow next to the active column header.
///
/// The active column used to be signalled by colour alone, so the direction
/// of the sort was invisible unless the user happened to find the separate
/// direction button in the toolbar.
fn paint_sort_arrow(
    painter: &egui::Painter,
    center: Pos2,
    is_active: bool,
    sort_order: SortOrder,
    color: egui::Color32,
) {
    if !is_active {
        return;
    }
    let ascending = sort_order == SortOrder::Ascending;
    let stroke = Stroke::new(1.5, color);
    let tip = if ascending {
        center.y - 4.0
    } else {
        center.y + 4.0
    };
    let barbs = if ascending {
        center.y + 1.0
    } else {
        center.y - 1.0
    };
    painter.add(egui::Shape::line(
        vec![Pos2::new(center.x, tip), Pos2::new(center.x, barbs)],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(center.x - 3.5, barbs),
            Pos2::new(center.x, tip),
            Pos2::new(center.x + 3.5, barbs),
        ],
        stroke,
    ));
}

/// Paint the table header and make every column a sort target and its
/// boundary a drag handle.
///
/// The header is laid out from the same [`TableColumns`] the rows use, so the
/// two can never drift apart.
pub(crate) struct HeaderContext<'a, 'b> {
    pub tracks: &'a [Track],
    pub sort: (SortField, SortOrder),
    pub column_preset: &'a ColumnPreset,
    pub theme: &'a Theme,
    pub selected_track_ids: &'a mut HashSet<TrackId>,
    pub last_clicked_index: &'b mut Option<usize>,
}

pub(crate) fn render_header(
    ui: &mut Ui,
    cols: &TableColumns,
    header: &mut HeaderContext<'_, '_>,
    action: &mut SongsTableAction,
) {
    let tracks = header.tracks;
    let (current_sort, sort_order) = header.sort;
    let column_preset = header.column_preset;
    let theme = header.theme;
    let selected_track_ids = &mut *header.selected_track_ids;
    let last_clicked_index = &mut *header.last_clicked_index;
    let (header_rect, _) = ui.allocate_exact_size(Vec2::new(cols.width, 20.0), Sense::hover());
    let hp = ui.painter_at(header_rect);
    let header_y = header_rect.center().y;

    let header_cell =
        |ui: &mut egui::Ui, salt: &str, label: &str, x: f32, w: f32| -> egui::Response {
            let rect = Rect::from_min_size(
                Pos2::new(header_rect.min.x + x, header_rect.min.y),
                Vec2::new(w, 20.0),
            );
            let response = ui.interact(rect, ui.make_persistent_id(salt), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    tr_args!("Sort by {label}", "label" => crate::i18n::tr_literal_quiet(label)),
                )
            });
            response
        };

    // Column 1: select-all checkbox + the row-number sort target.
    let num_h_resp = header_cell(ui, "hdr_num", "track number", cols.num_x, COL_NUM_W);
    let all_selected =
        !tracks.is_empty() && tracks.iter().all(|t| selected_track_ids.contains(&t.id));
    let any_selected = tracks.iter().any(|t| selected_track_ids.contains(&t.id));
    let cb = Rect::from_center_size(
        Pos2::new(header_rect.min.x + cols.num_x + 16.0, header_y),
        Vec2::new(15.0, 15.0),
    );
    paint_checkbox(&hp, cb, all_selected, any_selected && !all_selected, theme);
    hp.text(
        Pos2::new(header_rect.min.x + cols.num_x + 42.0, header_y),
        egui::Align2::LEFT_CENTER,
        "#",
        crate::theme::font(12.0),
        theme.text_secondary,
    );
    if num_h_resp
        .on_hover_text(tr!(Msg::SC5E23A32409C57E6))
        .clicked()
    {
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let over_box = pointer
            .map(|p| p.x < header_rect.min.x + cols.num_x + 30.0)
            .unwrap_or(false);
        if over_box {
            if all_selected {
                selected_track_ids.clear();
            } else {
                for t in tracks.iter() {
                    selected_track_ids.insert(t.id);
                }
            }
            *last_clicked_index = None;
        } else {
            action.sort_field_changed = Some(SortField::TrackNumber);
        }
    }

    // Column 2: title.
    let title_h_resp = header_cell(
        ui,
        "hdr_title",
        "title",
        cols.title_x,
        cols.title_text_w + cols.art_inset,
    );
    let title_col = if current_sort == SortField::Title {
        theme.accent_highlight
    } else {
        theme.text_secondary
    };
    let title_label = hp.layout_no_wrap("TITLE".to_string(), crate::theme::font(12.0), title_col);
    let title_label_w = title_label.size().x;
    hp.galley(
        Pos2::new(
            header_rect.min.x + cols.title_text_x,
            header_y - title_label.size().y * 0.5,
        ),
        title_label,
        title_col,
    );
    paint_sort_arrow(
        &hp,
        Pos2::new(
            header_rect.min.x + cols.title_text_x + title_label_w + 8.0,
            header_y,
        ),
        current_sort == SortField::Title,
        sort_order,
        title_col,
    );
    if title_h_resp
        .on_hover_text(tr!(Msg::S1D45DD9F445ECA8C))
        .clicked()
    {
        action.sort_field_changed = Some(SortField::Title);
    }

    // Remaining preset columns, in the order the user chose.
    for span in &cols.spans {
        if span.column == SongColumn::Title {
            continue;
        }
        let sort = span.column.sort_field();
        let is_sorted = sort.is_some_and(|field| field == current_sort);
        let header_col = if is_sorted {
            theme.accent_highlight
        } else {
            theme.text_secondary
        };
        let salt = format!("hdr_col_{:?}", span.column);
        let resp = header_cell(ui, &salt, &span.column.label(), span.x, span.w);
        let label = hp.layout_no_wrap(
            span.column.label().to_uppercase(),
            crate::theme::font(12.0),
            header_col,
        );
        let label_w = label.size().x;
        hp.galley(
            Pos2::new(header_rect.min.x + span.x, header_y - label.size().y * 0.5),
            label,
            header_col,
        );
        if let Some(field) = sort {
            paint_sort_arrow(
                &hp,
                Pos2::new(header_rect.min.x + span.x + label_w + 8.0, header_y),
                is_sorted,
                sort_order,
                header_col,
            );
            if resp
                .on_hover_text(tr_args!(
                    "Sort by {column}",
                    "column" => span.column.label()
                ))
                .clicked()
            {
                action.sort_field_changed = Some(field);
            }
        }
    }

    // Column 5: duration.
    let clock_resp = header_cell(ui, "hdr_duration", "duration", cols.duration_x, COL_TIME_W);
    let clock_col = if current_sort == SortField::Duration {
        theme.accent_highlight
    } else {
        theme.text_secondary
    };
    let clock_icon_rect = Rect::from_center_size(
        Pos2::new(
            header_rect.min.x + cols.duration_x + COL_TIME_W * 0.5,
            header_y,
        ),
        Vec2::new(14.0, 14.0),
    );
    crate::components::icons::draw_clock(ui, clock_icon_rect, clock_col);
    if clock_resp
        .on_hover_text(tr!(Msg::SDE0B06B549269586))
        .clicked()
    {
        action.sort_field_changed = Some(SortField::Duration);
    }

    // Column 6: rating.
    let rating_h_resp = header_cell(ui, "hdr_rating", "rating", cols.rating_x, cols.rating_w);
    let rating_col = if current_sort == SortField::Rating {
        theme.accent_highlight
    } else {
        theme.text_secondary
    };
    let rating_label =
        hp.layout_no_wrap("RATING".to_string(), crate::theme::font(12.0), rating_col);
    let rating_label_w = rating_label.size().x;
    hp.galley(
        Pos2::new(
            header_rect.min.x + cols.rating_x + (cols.rating_w - rating_label_w) * 0.5,
            header_y - rating_label.size().y * 0.5,
        ),
        rating_label,
        rating_col,
    );
    if rating_h_resp
        .on_hover_text(tr!(Msg::S3E71E2EC5E3B3043))
        .clicked()
    {
        action.sort_field_changed = Some(SortField::Rating);
    }

    // Column 7: favorites.
    let heart_resp = header_cell(ui, "hdr_fav", "favorite", cols.favorite_x, COL_FAV_W);
    let heart_icon_rect = Rect::from_center_size(
        Pos2::new(
            header_rect.min.x + cols.favorite_x + COL_FAV_W * 0.5,
            header_y,
        ),
        Vec2::new(14.0, 14.0),
    );
    crate::components::icons::draw_heart(ui, heart_icon_rect, theme.text_secondary, false);
    if heart_resp
        .on_hover_text(tr!(Msg::S5C1B64888710263F))
        .clicked()
    {
        action.sort_field_changed = Some(SortField::Favorite);
    }

    // ── Draggable column separators ─────────────────────────────────
    // The separator is a real widget: it gets an accessible name, a
    // resize cursor and a drag state, rather than being a painted line
    // that happens to respond to the mouse.
    for boundary in 0..cols.spans.len().saturating_sub(1) {
        let span = cols.spans[boundary];
        let x = span.x + span.w + COL_GAP * 0.5;
        let sep_rect = Rect::from_min_size(
            Pos2::new(header_rect.min.x + x - 4.0, header_rect.min.y),
            Vec2::new(8.0, 20.0),
        );
        let sep = ui.interact(
            sep_rect,
            ui.make_persistent_id(("column_separator", boundary)),
            Sense::click_and_drag(),
        );
        if sep.hovered() || sep.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            hp.line_segment(
                [
                    Pos2::new(sep_rect.center().x, header_rect.min.y),
                    Pos2::new(sep_rect.center().x, header_rect.max.y),
                ],
                Stroke::new(1.0_f32, theme.accent_highlight),
            );
        }
        let label = tr_args!(
            "Resize the {column} column",
            "column" => span.column.label()
        );
        sep.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if sep.dragged() {
            let dx = ui.input(|i| i.pointer.delta().x);
            let next = column_preset.drag(boundary, dx / cols.flexible_w.max(1.0));
            action.column_preset_changed = Some(next);
        }
        if sep.drag_stopped() {
            action.column_drag_finished = true;
        }
    }

    // The rating column's right edge is draggable too. It is fixed
    // width, so this changes the pixel width rather than a share.
    let rating_sep_rect = Rect::from_min_size(
        Pos2::new(header_rect.min.x + cols.favorite_x - 4.0, header_rect.min.y),
        Vec2::new(8.0, 20.0),
    );
    let rating_sep = ui.interact(
        rating_sep_rect,
        ui.make_persistent_id("column_separator_rating"),
        Sense::click_and_drag(),
    );
    if rating_sep.hovered() || rating_sep.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        hp.line_segment(
            [
                Pos2::new(rating_sep_rect.center().x, header_rect.min.y),
                Pos2::new(rating_sep_rect.center().x, header_rect.max.y),
            ],
            Stroke::new(1.0_f32, theme.accent_highlight),
        );
    }
    rating_sep.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Resize the Rating column"))
    });
    if rating_sep.dragged() {
        let dx = ui.input(|i| i.pointer.delta().x);
        action.rating_width_changed =
            Some((cols.rating_w + dx).clamp(COL_RATING_W_MIN, COL_RATING_W_MAX));
    }
    if rating_sep.drag_stopped() {
        action.column_drag_finished = true;
    }
}
