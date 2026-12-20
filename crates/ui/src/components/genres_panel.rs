use crate::components::track_collection::{view_toggle, TrackCollection, TrackSubtitle};
use crate::services::ArtworkService;
use crate::theme::Theme;
use domain::ids::TrackId;
use domain::models::{Genre, Track, ViewMode};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};

pub struct GenresViewAction {
    pub play_genre: Option<String>,
    pub queue_genre: Option<String>,
    pub play_track: Option<TrackId>,
    pub toggle_favorite: Option<TrackId>,
    /// The user switched the detail page between list and grid.
    pub view_changed: Option<ViewMode>,
    /// The empty state asked to open the folder manager.
    pub open_folders: bool,
}

pub struct GenresView<'a> {
    pub genres: &'a [Genre],
    pub selected_genre: &'a mut Option<String>,
    pub genre_tracks: &'a [Track],
    pub active_track_id: Option<TrackId>,
    pub is_playing: bool,
    pub favorite_track_ids: &'a std::collections::HashSet<TrackId>,
    /// The artwork service, so the list/grid can load cover thumbnails.
    pub artwork: &'a mut ArtworkService,
    /// List or grid form for the songs on this page.
    pub collection_view: ViewMode,
    pub theme: &'a Theme,
}

impl<'a> GenresView<'a> {
    pub fn show(self, ui: &mut Ui) -> GenresViewAction {
        let mut action = GenresViewAction {
            play_genre: None,
            queue_genre: None,
            play_track: None,
            toggle_favorite: None,
            view_changed: None,
            open_folders: false,
        };

        let untagged = tr!("Untagged");
        if let Some(sel_name) = self.selected_genre.clone() {
            // ── Genre Detail View ──────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(self.theme.space_lg, 0.0);

                let back_btn = egui::Button::new(
                    egui::RichText::new(tr!("‹ Back to Genres"))
                        .font(crate::theme::font(13.5))
                        .color(self.theme.accent_highlight),
                )
                .fill(self.theme.bg_pill)
                .corner_radius(CornerRadius::same(self.theme.radius_md));

                if ui.add(back_btn).clicked() {
                    *self.selected_genre = None;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(view) =
                        view_toggle(ui, self.collection_view, self.theme, "genre_detail")
                    {
                        action.view_changed = Some(view);
                    }
                });
            });

            ui.add_space(8.0);

            // Genre Header Card
            let header_frame = egui::Frame::NONE
                .fill(self.theme.bg_card)
                .stroke(Stroke::new(1.0_f32, self.theme.border_card))
                .corner_radius(CornerRadius::same(self.theme.radius_lg))
                .inner_margin(egui::Margin::same(self.theme.space_3xl as i8));

            header_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(self.theme.space_4xl, 0.0);

                    // Genre Icon Box
                    let box_size = Vec2::new(80.0, 80.0);
                    let (box_rect, _) = ui.allocate_exact_size(box_size, Sense::hover());
                    let p = ui.painter_at(box_rect);
                    p.rect_filled(
                        box_rect,
                        CornerRadius::same(self.theme.radius_lg),
                        self.theme.artwork_placeholder,
                    );
                    p.rect_stroke(
                        box_rect,
                        CornerRadius::same(self.theme.radius_lg),
                        Stroke::new(1.2_f32, self.theme.accent_warm),
                        egui::StrokeKind::Inside,
                    );
                    crate::components::icons::draw_genres(
                        ui,
                        box_rect.shrink2(Vec2::new(20.0, 20.0)),
                        self.theme.accent_warm,
                    );

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, self.theme.space_xs);
                        ui.label(
                            egui::RichText::new(tr!("GENRE"))
                                .font(crate::theme::font(11.0))
                                .strong()
                                .color(self.theme.accent_highlight),
                        );
                        ui.label(
                            egui::RichText::new(if sel_name.is_empty() {
                                &untagged
                            } else {
                                &sel_name
                            })
                            .font(crate::theme::font(22.0))
                            .strong()
                            .color(self.theme.text_primary),
                        );
                        ui.label(
                            egui::RichText::new(crate::components::count_label(
                                self.genre_tracks.len(),
                                "song",
                                "songs",
                            ))
                            .font(crate::theme::font(12.5))
                            .color(self.theme.text_muted),
                        );

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let play_all_btn = egui::Button::new(
                                egui::RichText::new(tr!("Play All"))
                                    .font(crate::theme::font(12.5))
                                    .color(Color32::WHITE),
                            )
                            .fill(self.theme.accent)
                            .corner_radius(CornerRadius::same(self.theme.radius_md));

                            if ui.add(play_all_btn).clicked() {
                                action.play_genre = Some(sel_name.clone());
                            }

                            let queue_all_btn = egui::Button::new(
                                egui::RichText::new(tr!("Queue All"))
                                    .font(crate::theme::font(12.5))
                                    .color(self.theme.text_primary),
                            )
                            .fill(self.theme.bg_pill)
                            .corner_radius(CornerRadius::same(self.theme.radius_md));

                            if ui.add(queue_all_btn).clicked() {
                                action.queue_genre = Some(sel_name.clone());
                            }
                        });
                    });
                });
            });

            ui.add_space(10.0);

            let collection = TrackCollection {
                tracks: self.genre_tracks,
                active_track_id: self.active_track_id,
                favorite_track_ids: self.favorite_track_ids,
                artwork: self.artwork,
                view: self.collection_view,
                subtitle: TrackSubtitle::ArtistAndAlbum,
                id_salt: "genre_tracks",
                theme: self.theme,
            }
            .show(ui);

            if let Some(id) = collection.play_track {
                action.play_track = Some(id);
            }
            if let Some(id) = collection.toggle_favorite {
                action.toggle_favorite = Some(id);
            }
        } else {
            // ── Genres Grid View ───────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(self.theme.space_lg, 0.0);
                ui.label(
                    egui::RichText::new(tr!("Genres"))
                        .font(crate::theme::font(24.0))
                        .strong()
                        .color(self.theme.text_primary),
                );
                ui.label(
                    egui::RichText::new(crate::components::count_label(
                        self.genres.len(),
                        "genre",
                        "genres",
                    ))
                    .font(crate::theme::font(13.5))
                    .color(self.theme.text_muted),
                );
            });

            ui.add_space(10.0);

            if self.genres.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(tr!("No genres found in library"))
                            .font(crate::theme::font(15.0))
                            .color(self.theme.text_muted),
                    );
                    ui.add_space(12.0);
                    let cta = egui::Button::new(
                        egui::RichText::new(tr!("Add a music folder"))
                            .font(crate::theme::font(13.0))
                            .color(eframe::egui::Color32::WHITE),
                    )
                    .fill(self.theme.accent)
                    .corner_radius(eframe::egui::CornerRadius::same(self.theme.radius_md))
                    .min_size(eframe::egui::Vec2::new(158.0, 32.0));
                    if ui.add(cta).clicked() {
                        action.open_folders = true;
                    }
                });
            } else {
                // Virtualized like the albums grid: only visible rows
                // are built, whatever the library size.
                let minimum = self.theme.card_w.max(196.);
                let card_h = 76.0;
                let avail_w = ui.available_width() - ui.spacing().scroll.allocated_width();
                let gap = self.theme.card_gutter;
                let cols = ((avail_w + gap) / (minimum + gap)).floor().max(1.0) as usize;
                let total_rows = self.genres.len().div_ceil(cols);
                let row_height = card_h;

                egui::ScrollArea::vertical()
                    .id_salt("genres_grid_scroll")
                    .show_rows(ui, row_height, total_rows, |ui, row_range| {
                        let card_w = ((ui.available_width() + gap) / cols as f32 - gap)
                            .floor()
                            .max(1.0);
                        for row_idx in row_range {
                            let start = row_idx * cols;
                            let end = (start + cols).min(self.genres.len());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                                for genre in &self.genres[start..end] {
                                    let title = if genre.name.is_empty() {
                                        untagged.as_str()
                                    } else {
                                        genre.name.as_str()
                                    };
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(card_w, card_h),
                                        Sense::click(),
                                    );
                                    resp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            format!("Genre {}, {} songs", title, genre.track_count),
                                        )
                                    });
                                    let p = ui.painter_at(rect);

                                    let bg = if resp.hovered() || resp.has_focus() {
                                        self.theme.bg_card_hover
                                    } else {
                                        self.theme.bg_card
                                    };
                                    p.rect_filled(
                                        rect,
                                        CornerRadius::same(self.theme.radius_lg),
                                        bg,
                                    );
                                    p.rect_stroke(
                                        rect,
                                        CornerRadius::same(self.theme.radius_lg),
                                        Stroke::new(1.0_f32, self.theme.border_card),
                                        egui::StrokeKind::Inside,
                                    );

                                    let cy = rect.center().y;
                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(rect.min.x + 28.0, cy),
                                        Vec2::new(28.0, 28.0),
                                    );
                                    crate::components::icons::draw_genres(
                                        ui,
                                        icon_rect,
                                        self.theme.accent_warm,
                                    );

                                    let text_w = (rect.width() - 64.).max(1.);
                                    let name = crate::components::text::truncated_galley(
                                        &p,
                                        title,
                                        crate::theme::font(14.),
                                        self.theme.text_primary,
                                        text_w,
                                    );
                                    if name.elided {
                                        resp.clone().on_hover_text(title);
                                    }
                                    let count = crate::components::text::truncated_galley(
                                        &p,
                                        crate::components::count_label(
                                            genre.track_count as usize,
                                            "song",
                                            "songs",
                                        ),
                                        crate::theme::font(12.),
                                        self.theme.text_secondary,
                                        text_w,
                                    );
                                    for (galley, y) in [(name, cy - 9.), (count, cy + 10.)] {
                                        p.galley(
                                            Pos2::new(rect.left() + 52., y - galley.size().y * 0.5),
                                            galley,
                                            self.theme.text_primary,
                                        );
                                    }
                                    if resp.clicked() {
                                        *self.selected_genre = Some(genre.name.clone());
                                    }
                                }
                            });
                        }
                    });
            }
        }

        action
    }
}
