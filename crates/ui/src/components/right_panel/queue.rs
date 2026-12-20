//! The Queue tab of the right panel.
use eframe::egui::{self, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use super::{RightPanel, RightPanelAction};
use crate::components::text::format_duration;
use crate::components::text::truncated_galley;

impl<'a> RightPanel<'a> {
    pub(super) fn render_queue_tab(&mut self, ui: &mut egui::Ui, action: &mut RightPanelAction) {
        // Queue Tab Content. "Up Next" starts after the current track.
        let qlen = self.queue_tracks.len();
        let start = self
            .current_queue_idx
            .filter(|&i| i < qlen)
            .map_or(0, |i| i + 1);
        if let Some(track) = self.current_track {
            ui.collapsing(tr!("Track Details & Properties"), |ui| {
                ui.label(egui::RichText::new(&track.title).strong());
                ui.label(&track.artist);
                if track.sample_rate > 0 && track.channels > 0 {
                    ui.label(format!(
                        "{} · {} Hz · {} ch",
                        track.format, track.sample_rate, track.channels
                    ));
                } else {
                    ui.label(&track.format);
                }
                ui.horizontal_wrapped(|ui| {
                    action.properties = ui.button(tr!("Track Details & Properties")).clicked();
                    action.signal = ui.button(tr!("Signal path")).clicked();
                    action.loudness = ui.button(tr!("Loudness Inspector")).clicked();
                    action.history = ui.button(tr!("Listening History")).clicked();
                });
            });
        }
        let upcoming_len = qlen.saturating_sub(start);

        let display_len = upcoming_len;

        // Header: "Up Next" and "X songs • MM:SS"
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!("Up Next"))
                    .font(crate::theme::font(15.5))
                    .strong()
                    .color(self.theme.text_primary),
            );

            let total_dur: f32 = self.queue_tracks[start..]
                .iter()
                .map(|t| t.duration_secs)
                .sum();
            let dur_str = format_duration(total_dur as f64);
            let summary_str = format!(
                "{} • {}",
                crate::components::count_label(upcoming_len, "song", "songs"),
                dur_str
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(summary_str)
                        .font(crate::theme::font(12.0))
                        .color(self.theme.text_secondary),
                );
            });
        });

        ui.add_space(6.0);

        // An empty queue gets an explanation rather than a
        // blank panel with a "Clear Queue" button under it.
        if upcoming_len == 0 {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(if qlen == 0 {
                        tr!("Nothing queued")
                    } else {
                        tr!("End of the queue")
                    })
                    .font(crate::theme::font(13.5))
                    .strong()
                    .color(self.theme.text_secondary),
                );
                ui.add_space(3.0);
                action.search = ui.button(tr!("Search library")).clicked();
                action.history = ui.link(tr!("Listening History")).clicked();
            });
        }

        // List of Queue items — virtualized, only visible rows are
        // built, and covers are fetched lazily for those rows.
        let item_height = 46.0;
        let queue_tracks = self.queue_tracks;
        let theme = self.theme;
        let artwork = &mut *self.artwork;
        // Keep Clear Queue outside the scrolling list and reserve its
        // space so it remains reachable at every panel height.
        let clear_queue_reserved_h = if self.queue_tracks.is_empty() {
            0.0
        } else {
            42.0 + self.theme.space_lg * 2.0
        };
        let queue_max_h = (ui.available_height() - clear_queue_reserved_h).max(0.0);
        let queue_drag_key = egui::Id::NULL.with("shadowplayer_queue_drag_source");
        let queue_drop_key = egui::Id::NULL.with("shadowplayer_queue_drop_target");

        egui::ScrollArea::vertical()
            .id_salt("queue_items_scroll")
            .max_height(queue_max_h)
            .auto_shrink([false, false])
            .show_rows(ui, item_height, display_len, |ui, row_range| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                let ctx = ui.ctx().clone();
                let mut art_budget = 4usize;

                for disp_idx in row_range {
                    let orig_idx = start + disp_idx;
                    let track = &queue_tracks[orig_idx];
                    let item_width = ui.available_width();

                    let (item_rect, item_resp) =
                        ui.allocate_exact_size(
                            Vec2::new(item_width, item_height),
                            Sense::click_and_drag(),
                        );
                    let rect = Rect::from_min_max(
                        Pos2::new(item_rect.min.x, item_rect.min.y + 1.0),
                        Pos2::new(item_rect.max.x, item_rect.max.y - 1.0),
                    );

                    item_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            tr_args!("Play {title} by {artist}", "title" => &track.title, "artist" => &track.artist),
                        )
                    });
                    let painter = ui.painter_at(rect);
                    if item_resp.hovered() {
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(self.theme.radius_sm),
                            theme.bg_card_hover,
                        );
                    }

                    let cy = rect.center().y;

                    // Drag anywhere on a row to rearrange it; right-click opens
                    // the context menu to remove the track.
                    if item_resp.drag_started() {
                        ctx.data_mut(|d| d.insert_temp(queue_drag_key, orig_idx));
                        ctx.data_mut(|d| d.remove_temp::<usize>(queue_drop_key));
                    }
                    let dragging = ctx.data(|d| d.get_temp::<usize>(queue_drag_key).is_some());
                    if dragging && item_resp.hovered() {
                        ctx.data_mut(|d| d.insert_temp(queue_drop_key, orig_idx));
                    }
                    if item_resp.drag_stopped() {
                        let from = ctx.data(|d| d.get_temp::<usize>(queue_drag_key));
                        let to = ctx.data(|d| d.get_temp::<usize>(queue_drop_key));
                        ctx.data_mut(|d| {
                            d.remove_temp::<usize>(queue_drag_key);
                            d.remove_temp::<usize>(queue_drop_key);
                        });
                        if let (Some(from), Some(to)) = (from, to) {
                            if from != to {
                                let max_idx = qlen.saturating_sub(1);
                                let to = to.clamp(start, max_idx);
                                if from != to {
                                    action.move_queue =
                                        Some((from, to as isize - from as isize));
                                    action.play_queue_index = None;
                                }
                            }
                        }
                    }

                    if item_resp.clicked() {
                        action.play_queue_index = Some(orig_idx);
                    }

                    item_resp.context_menu(|ui| {
                        if ui
                            .button(tr!("Remove"))
                            .on_hover_text(
                                tr_args!("Remove {title} from the queue", "title" => &track.title),
                            )
                            .clicked()
                        {
                            action.remove_queue_index = Some(orig_idx);
                            action.play_queue_index = None;
                            ui.close();
                        }
                    });

                    painter.text(
                        Pos2::new(rect.min.x + 4.0, cy),
                        egui::Align2::LEFT_CENTER,
                        format!("{}", disp_idx + 1),
                        crate::theme::font(12.0),
                        theme.text_muted,
                    );

                    // Thumbnail (lazy)
                    let thumb_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x + 22.0, cy - 18.0),
                        Vec2::new(36.0, 36.0),
                    );
                    let tex =
                        crate::components::songs_table::art_for(artwork, &ctx, &mut art_budget, track);

                    if let Some(tex) = &tex {
                        egui::Image::new(tex)
                            .corner_radius(CornerRadius::same(self.theme.radius_sm))
                            .fit_to_exact_size(Vec2::new(36.0, 36.0))
                            .paint_at(ui, thumb_rect);
                    } else {
                        painter.rect_filled(
                            thumb_rect,
                            CornerRadius::same(self.theme.radius_sm),
                            theme.bg_pill,
                        );
                        crate::components::icons::draw_disc(
                            ui,
                            thumb_rect.shrink2(Vec2::new(8.0, 8.0)),
                            theme.accent_warm,
                        );
                    }

                    // Stacked Title + Artist using the full row width now that
                    // row removal lives in the right-click context menu.
                    let text_left = rect.min.x + 64.0;
                    let text_w = (rect.max.x - 10.0 - text_left).max(0.0);
                    let title_g = truncated_galley(
                        &painter,
                        &track.title,
                        crate::theme::font(12.8),
                        theme.text_primary,
                        text_w,
                    );
                    painter.galley(
                        Pos2::new(text_left, cy - 7.0 - title_g.size().y * 0.5),
                        title_g,
                        theme.text_primary,
                    );
                    let artist_g = truncated_galley(
                        &painter,
                        &track.artist,
                        crate::theme::font(11.2),
                        theme.text_muted,
                        text_w,
                    );
                    painter.galley(
                        Pos2::new(text_left, cy + 8.0 - artist_g.size().y * 0.5),
                        artist_g,
                        theme.text_muted,
                    );
                }
            });

        // Clear Queue button INSIDE card at bottom (matching mockup).
        // It is pointless while there is nothing to clear.
        if !self.queue_tracks.is_empty() {
            if queue_max_h > 0.0 {
                ui.add_space(8.0);
            }
            ui.vertical_centered(|ui| {
                let clear_w = ui.available_width().max(0.0);
                let (clear_rect, clear_resp) =
                    ui.allocate_exact_size(Vec2::new(clear_w, 32.0), Sense::click());
                clear_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Clear queue"))
                });
                let p = ui.painter_at(clear_rect);
                let bg = if clear_resp.hovered() {
                    self.theme.bg_card_hover
                } else {
                    self.theme.bg_pill
                };
                p.rect_filled(clear_rect, CornerRadius::same(self.theme.radius_md), bg);
                p.rect_stroke(
                    clear_rect,
                    CornerRadius::same(self.theme.radius_md),
                    Stroke::new(1.0_f32, self.theme.border_subtle),
                    egui::StrokeKind::Inside,
                );
                let trash_rect = Rect::from_center_size(
                    Pos2::new(clear_rect.center().x - 42.0, clear_rect.center().y),
                    Vec2::new(16.0, 16.0),
                );
                crate::components::icons::draw_trash(ui, trash_rect, self.theme.text_secondary);
                p.text(
                    Pos2::new(clear_rect.center().x - 24.0, clear_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Clear Queue",
                    crate::theme::font(12.5),
                    self.theme.text_secondary,
                );

                if clear_resp.clicked() {
                    action.clear_queue = true;
                }
            });
        }
    }
}
