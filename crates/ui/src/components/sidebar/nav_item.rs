//! Plain navigation rows for the rail.

use super::{NavItem, SideBar};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Ui, Vec2};

impl<'a> SideBar<'a> {
    pub(super) fn render_nav_item(&mut self, ui: &mut Ui, item: NavItem, label: &str) {
        let is_active = self.active_item == item;
        let height = if self.rail { 40.0 } else { 38.0 };
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());

        if response.clicked() {
            (self.on_select)(item);
        }

        let painter = ui.painter_at(rect);
        let is_hovered = response.hovered();

        // The active fill fades in rather than snapping. The id is the item's
        // label, so there is one animation state per navigation item.
        let active_t = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id(("nav", label)),
            is_active,
            self.theme.motion_time(0.16),
        );
        let hover_t = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id(("nav_hover", label)),
            is_hovered && !is_active,
            self.theme.motion_time(0.12),
        );
        let fill = if is_active {
            crate::theme::lerp_color(self.theme.bg_card_hover, self.theme.accent, active_t)
        } else {
            crate::theme::lerp_color(Color32::TRANSPARENT, self.theme.bg_card_hover, hover_t)
        };
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(self.theme.radius_md), fill);
        }

        let text_color = if is_active {
            self.theme.text_primary
        } else {
            crate::theme::lerp_color(self.theme.text_secondary, self.theme.text_primary, hover_t)
        };

        // Render Icon
        let icon_center = if self.rail {
            rect.center()
        } else {
            Pos2::new(rect.min.x + 22.0, rect.center().y)
        };
        let icon_rect = Rect::from_center_size(icon_center, Vec2::new(20.0, 20.0));
        match item {
            NavItem::Home => crate::components::icons::draw_home(ui, icon_rect, text_color),
            NavItem::Albums => crate::components::icons::draw_disc(ui, icon_rect, text_color),
            NavItem::Artists => crate::components::icons::draw_artist(ui, icon_rect, text_color),
            NavItem::Genres => crate::components::icons::draw_genres(ui, icon_rect, text_color),
            NavItem::Folders => crate::components::icons::draw_folder(ui, icon_rect, text_color),
            NavItem::Settings => crate::components::icons::draw_gear(ui, icon_rect, text_color),
            NavItem::Help => crate::components::icons::draw_help(ui, icon_rect, text_color),
            _ => {}
        }

        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, label));
        if self.rail {
            let _ = response.on_hover_text(label);
        } else {
            // Render Label
            let label_pos = Pos2::new(rect.min.x + 44.0, rect.center().y);
            painter.text(
                label_pos,
                egui::Align2::LEFT_CENTER,
                label,
                crate::theme::font(13.8),
                text_color,
            );
        }
    }
}
