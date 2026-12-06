//! Playlist rows for the navigation rail: smart, user, and badged items.

use super::{NavItem, SideBar};
use domain::models::Playlist;
use domain::smart::SmartPlaylist;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Ui, Vec2};

impl<'a> SideBar<'a> {
    pub(super) fn render_smart_playlist_item(&mut self, ui: &mut Ui, playlist: &SmartPlaylist) {
        let item = NavItem::SmartPlaylist(playlist.id);
        if self.rail {
            let is_active = self.active_item == item;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
            if response.clicked() {
                (self.on_select)(item);
            }
            let painter = ui.painter_at(rect);
            if is_active {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(self.theme.radius_md),
                    self.theme.accent,
                );
            } else if response.hovered() {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(self.theme.radius_md),
                    self.theme.bg_card_hover,
                );
            }
            crate::components::icons::draw_filter(
                ui,
                Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                if is_active {
                    crate::theme::on_fill(self.theme.accent)
                } else {
                    self.theme.info
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    is_active,
                    tr_args!("Smart playlist: {name}", "name" => &playlist.name),
                )
            });
            let _ = response
                .on_hover_text(tr_args!("Smart playlist: {name}", "name" => &playlist.name));
            return;
        }
        let is_active = self.active_item == item;
        let height = 34.0;
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                is_active,
                tr_args!("Smart playlist: {name}", "name" => &playlist.name),
            )
        });

        let trash_rect = Rect::from_center_size(
            Pos2::new(rect.max.x - 12.0, rect.center().y),
            Vec2::new(24.0, 24.0),
        );
        let trash_id = ui.make_persistent_id(format!("del_sp_{}", playlist.id));
        let trash_resp = ui
            .interact(trash_rect, trash_id, Sense::click())
            .on_hover_text(tr!(Msg::S4161CC1EC08A7B2F));
        trash_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Delete smart playlist"))
        });

        if trash_resp.clicked() {
            (self.on_delete_smart_playlist)(playlist.id);
        } else if response.clicked() {
            (self.on_select)(item);
        }

        let painter = ui.painter_at(rect);
        let is_hovered = response.hovered();

        if is_active {
            painter.rect_filled(
                rect,
                CornerRadius::same(self.theme.radius_sm),
                self.theme.info,
            );
        } else if is_hovered {
            painter.rect_filled(
                rect,
                CornerRadius::same(self.theme.radius_sm),
                self.theme.bg_card_hover,
            );
        }

        let text_color = if is_active || is_hovered {
            self.theme.text_primary
        } else {
            self.theme.text_secondary
        };

        // A filter glyph marks rule-based playlists.
        crate::components::icons::draw_filter(
            ui,
            Rect::from_center_size(
                Pos2::new(rect.min.x + 14.0, rect.center().y),
                Vec2::new(13.0, 13.0),
            ),
            if is_active {
                crate::theme::on_fill(self.theme.accent)
            } else {
                self.theme.info
            },
        );

        // Delete trash icon
        let trash_color = if trash_resp.hovered() {
            self.theme.accent_warm
        } else if is_hovered || is_active {
            self.theme.text_secondary
        } else {
            self.theme.text_muted.gamma_multiply(0.6)
        };
        crate::components::icons::draw_trash(ui, trash_rect, trash_color);

        // Smart playlist name
        let max_label_w = (rect.width() - 28.0 - 24.0).max(20.0);
        let mut job = egui::text::LayoutJob::simple_singleline(
            playlist.name.clone(),
            crate::theme::font(12.5),
            text_color,
        );
        job.wrap.max_width = max_label_w;
        job.wrap.break_anywhere = false;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(
            Pos2::new(rect.min.x + 26.0, rect.center().y - galley.size().y * 0.5),
            galley,
            text_color,
        );
    }

    pub(super) fn render_user_playlist_item(&mut self, ui: &mut Ui, playlist: &Playlist) {
        let item = NavItem::Playlist(playlist.id);
        if self.rail {
            let is_active = self.active_item == item;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
            if response.clicked() {
                (self.on_select)(item);
            }
            let painter = ui.painter_at(rect);
            if is_active {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(self.theme.radius_md),
                    self.theme.accent,
                );
            } else if response.hovered() {
                painter.rect_filled(
                    rect,
                    CornerRadius::same(self.theme.radius_md),
                    self.theme.bg_card_hover,
                );
            }
            crate::components::icons::draw_list_icon(
                ui,
                Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                if is_active {
                    crate::theme::on_fill(self.theme.accent)
                } else {
                    self.theme.accent_warm
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    true,
                    is_active,
                    tr_args!("Playlist: {name}", "name" => &playlist.name),
                )
            });
            let _ = response.on_hover_text(tr_args!("Playlist: {name}", "name" => &playlist.name));
            return;
        }
        let is_active = self.active_item == item;
        let height = 34.0;
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                is_active,
                tr_args!("Playlist: {name}", "name" => &playlist.name),
            )
        });

        let trash_rect = Rect::from_center_size(
            Pos2::new(rect.max.x - 12.0, rect.center().y),
            Vec2::new(24.0, 24.0),
        );
        let trash_id = ui.make_persistent_id(format!("del_pl_{}", playlist.id));
        let trash_resp = ui
            .interact(trash_rect, trash_id, Sense::click())
            .on_hover_text(tr!(Msg::SAD9F16B467D53F18));
        trash_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Delete playlist"))
        });

        if trash_resp.clicked() {
            (self.on_delete_playlist)(playlist.id);
        } else if response.clicked() {
            (self.on_select)(NavItem::Playlist(playlist.id));
        }

        let painter = ui.painter_at(rect);
        let is_hovered = response.hovered();

        if is_active {
            painter.rect_filled(
                rect,
                CornerRadius::same(self.theme.radius_sm),
                self.theme.accent,
            );
        } else if is_hovered {
            painter.rect_filled(
                rect,
                CornerRadius::same(self.theme.radius_sm),
                self.theme.bg_card_hover,
            );
        }

        let text_color = if is_active || is_hovered {
            self.theme.text_primary
        } else {
            self.theme.text_secondary
        };

        // Icon
        let pl_icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 14.0, rect.center().y),
            Vec2::new(13.0, 13.0),
        );
        crate::components::icons::draw_list_icon(
            ui,
            pl_icon_rect,
            if is_active {
                crate::theme::on_fill(self.theme.accent)
            } else {
                self.theme.accent_warm
            },
        );

        // Delete trash icon
        let trash_color = if trash_resp.hovered() {
            self.theme.accent_warm
        } else if is_hovered || is_active {
            self.theme.text_secondary
        } else {
            self.theme.text_muted.gamma_multiply(0.6)
        };
        crate::components::icons::draw_trash(ui, trash_rect, trash_color);

        // Count badge
        let count_str = format!("{}", playlist.track_count);
        let count_pos = Pos2::new(rect.max.x - 24.0, rect.center().y);
        painter.text(
            count_pos,
            egui::Align2::RIGHT_CENTER,
            count_str,
            crate::theme::font(10.5),
            if is_active {
                crate::theme::on_fill(self.theme.accent)
            } else {
                self.theme.text_muted
            },
        );

        // Playlist name
        let max_label_w = (rect.width() - 28.0 - 46.0).max(20.0);
        let mut job = egui::text::LayoutJob::simple_singleline(
            playlist.name.clone(),
            crate::theme::font(12.5),
            text_color,
        );
        job.wrap.max_width = max_label_w;
        job.wrap.break_anywhere = false;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(
            Pos2::new(rect.min.x + 26.0, rect.center().y - galley.size().y * 0.5),
            galley,
            text_color,
        );
    }

    pub(super) fn render_playlist_badge_item(
        &mut self,
        ui: &mut Ui,
        item: NavItem,
        label: &str,
        badge_color: Color32,
    ) {
        let is_active = self.active_item == item;
        let height = if self.rail { 40.0 } else { 38.0 };
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());

        if response.clicked() {
            (self.on_select)(item);
        }

        let painter = ui.painter_at(rect);
        let is_hovered = response.hovered();

        // The active fill fades in rather than snapping. One animation state
        // per badge item.
        let active_t = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id(("badge", label)),
            is_active,
            self.theme.motion_time(0.16),
        );
        let fill = if is_active {
            crate::theme::lerp_color(
                self.theme.bg_card_hover,
                self.theme.bg_card_active,
                active_t,
            )
        } else if is_hovered {
            self.theme.bg_card_hover
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(self.theme.radius_md), fill);
        }

        // Draw colored rounded square badge
        let badge_center = if self.rail {
            rect.center()
        } else {
            Pos2::new(rect.min.x + 22.0, rect.center().y)
        };
        let badge_rect = Rect::from_center_size(badge_center, Vec2::new(24.0, 24.0));
        painter.rect_filled(
            badge_rect,
            CornerRadius::same(self.theme.radius_sm),
            badge_color,
        );
        let icon_sub_rect = badge_rect.shrink2(Vec2::new(4.5, 4.5));
        match item {
            NavItem::Favorites => {
                crate::components::icons::draw_heart(
                    ui,
                    icon_sub_rect,
                    crate::theme::on_fill(badge_color),
                    true,
                );
            }
            NavItem::RecentlyPlayed => {
                crate::components::icons::draw_clock(
                    ui,
                    icon_sub_rect,
                    crate::theme::on_fill(badge_color),
                );
            }
            NavItem::MostPlayed => {
                crate::components::icons::draw_bar_chart(
                    ui,
                    icon_sub_rect,
                    crate::theme::on_fill(badge_color),
                );
            }
            NavItem::RecentlyAdded => {
                crate::components::icons::draw_trending_up(
                    ui,
                    icon_sub_rect,
                    crate::theme::on_fill(badge_color),
                );
            }
            _ => {
                painter.circle_filled(badge_rect.center(), 3.5, crate::theme::on_fill(badge_color));
            }
        }

        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, label));
        if self.rail {
            let _ = response.on_hover_text(label);
            return;
        }

        // Label
        let text_color = if is_active || is_hovered {
            self.theme.text_primary
        } else {
            self.theme.text_secondary
        };

        painter.text(
            Pos2::new(rect.min.x + 44.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            crate::theme::font(13.8),
            text_color,
        );
    }
}
