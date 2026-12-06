//! Left navigation rail: library sections, playlists and the brand wordmark.
//!
//! Façade: the rail shell (`show`/`show_footer`) lives here; each row kind
//! is an inherent impl in its own submodule (`items`, `nav_item`).
//!
//! Pure drawing over borrowed state; selection changes are reported as typed
//! actions to the app coordinator.

use crate::theme::Theme;

mod items;
mod nav_item;
use domain::ids::PlaylistId;
use domain::models::Playlist;
use domain::smart::SmartPlaylist;
use eframe::egui::{self, Rect, Sense, Ui, Vec2};

/// The room the wordmark needs before it has to step its type down.
///
/// The sidebar is 208 px wide, and 200 px in the compact layout; after the
/// panel's own margins that leaves 184 px and 176 px.
const BRAND_FULL_WIDTH: f32 = 180.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavItem {
    Home,
    Albums,
    Artists,
    Genres,
    Folders,
    Favorites,
    RecentlyPlayed,
    MostPlayed,
    /// Newest additions to the library, by import time.
    RecentlyAdded,
    Playlist(PlaylistId),
    SmartPlaylist(PlaylistId),
    Settings,
    Help,
}

pub struct SideBar<'a> {
    pub active_item: NavItem,
    pub playlists: &'a [Playlist],
    pub smart_playlists: &'a [SmartPlaylist],
    pub theme: &'a Theme,
    /// Icon-only navigation for narrow windows. Every item keeps its tooltip
    /// and the playlist shortcuts remain reachable.
    pub rail: bool,
    pub on_select: Box<dyn FnMut(NavItem) + 'a>,
    pub on_create_playlist: Box<dyn FnMut() + 'a>,
    pub on_create_smart_playlist: Box<dyn FnMut() + 'a>,
    pub on_delete_playlist: Box<dyn FnMut(PlaylistId) + 'a>,
    pub on_delete_smart_playlist: Box<dyn FnMut(PlaylistId) + 'a>,
    pub on_edit_smart_playlist: Box<dyn FnMut(PlaylistId) + 'a>,
}

impl<'a> SideBar<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        active_item: NavItem,
        playlists: &'a [Playlist],
        smart_playlists: &'a [SmartPlaylist],
        theme: &'a Theme,
        rail: bool,
        on_select: impl FnMut(NavItem) + 'a,
        on_create_playlist: impl FnMut() + 'a,
        on_create_smart_playlist: impl FnMut() + 'a,
        on_delete_playlist: impl FnMut(PlaylistId) + 'a,
        on_delete_smart_playlist: impl FnMut(PlaylistId) + 'a,
        on_edit_smart_playlist: impl FnMut(PlaylistId) + 'a,
    ) -> Self {
        Self {
            active_item,
            playlists,
            smart_playlists,
            theme,
            rail,
            on_select: Box::new(on_select),
            on_create_playlist: Box::new(on_create_playlist),
            on_create_smart_playlist: Box::new(on_create_smart_playlist),
            on_delete_playlist: Box::new(on_delete_playlist),
            on_delete_smart_playlist: Box::new(on_delete_smart_playlist),
            on_edit_smart_playlist: Box::new(on_edit_smart_playlist),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.set_width(if self.rail {
                40.0
            } else {
                ui.available_width().max(120.0)
            });
            ui.spacing_mut().item_spacing = Vec2::new(0.0, if self.rail { 6.0 } else { 4.0 });

            // 1. Branding: logo + title + subtitle in the full sidebar, just
            // the mark in the rail.
            if self.rail {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::hover());
                crate::components::icons::draw_logo(
                    ui,
                    Rect::from_center_size(logo_rect.center(), Vec2::splat(28.0)),
                    self.theme.accent_warm,
                );
            } else {
                // The sidebar is 208 px wide, and 200 px in the compact
                // layout; after its own margins that leaves 184 px and
                // 176 px of room. At the full display size the wordmark is a
                // few pixels too wide in the compact layout, so step the
                // brand type down there instead of truncating "ShadowPla...".
                let compact_brand = ui.available_width() < BRAND_FULL_WIDTH;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(self.theme.space_lg, 0.0);

                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
                    crate::components::icons::draw_logo(ui, logo_rect, self.theme.accent_warm);

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, self.theme.space_xxs);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tr!("ShadowPlayer"))
                                    .font(crate::theme::font(if compact_brand {
                                        15.0
                                    } else {
                                        17.0
                                    }))
                                    .strong()
                                    .color(self.theme.text_primary),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tr!("Music for a better you"))
                                    .font(crate::theme::font(10.5))
                                    .color(self.theme.text_muted),
                            )
                            .truncate(),
                        );
                    });
                });
            }

            ui.add_space(if self.rail { 8.0 } else { 16.0 });

            // 2. Primary Navigation
            self.render_nav_item(ui, NavItem::Home, "Home");
            self.render_nav_item(ui, NavItem::Albums, "Albums");
            self.render_nav_item(ui, NavItem::Artists, "Artists");
            self.render_nav_item(ui, NavItem::Genres, "Genres");
            self.render_nav_item(ui, NavItem::Folders, "Folders");

            // 3. Playlists Header with Circular "+" Button
            ui.add_space(if self.rail { 8.0 } else { 16.0 });
            if self.rail {
                let (plus_rect, plus_resp) =
                    ui.allocate_exact_size(Vec2::new(40.0, 30.0), Sense::click());
                plus_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("New playlist"))
                });
                let plus_color = if plus_resp.hovered() {
                    self.theme.text_primary
                } else {
                    self.theme.text_muted
                };
                crate::components::icons::draw_plus_circle(
                    ui,
                    Rect::from_center_size(plus_rect.center(), Vec2::splat(18.0)),
                    plus_color,
                );
                if plus_resp
                    .on_hover_text(tr!(Msg::SD4F48AACA7B6E405))
                    .clicked()
                {
                    (self.on_create_playlist)();
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr!("Playlists"))
                            .font(crate::theme::font(13.0))
                            .color(self.theme.text_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let plus_id = ui.make_persistent_id("add_playlist_popup_btn");
                        let mut menu_open: bool =
                            ui.ctx().data(|d| d.get_temp(plus_id).unwrap_or(false));
                        let (plus_rect, plus_resp) =
                            ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                        let plus_color = if plus_resp.hovered() || menu_open {
                            self.theme.text_primary
                        } else {
                            self.theme.text_muted
                        };
                        crate::components::icons::draw_plus_circle(ui, plus_rect, plus_color);
                        plus_resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("New playlist"))
                        });
                        let _ = plus_resp.clone().on_hover_text(tr!(Msg::SD4F48AACA7B6E405));
                        if plus_resp.clicked() {
                            menu_open = !menu_open;
                            ui.ctx().data_mut(|d| d.insert_temp(plus_id, menu_open));
                        }
                        if menu_open {
                            let popup_pos = plus_rect.left_bottom() + Vec2::new(0.0, 4.0);
                            let mut close = false;
                            let mut popup_rect: Option<Rect> = None;
                            egui::Area::new(plus_id.with("popup"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(popup_pos)
                                .show(ui.ctx(), |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.set_min_width(140.0);
                                        if ui.button(tr!(Msg::SD50E805A69F8C016)).clicked() {
                                            (self.on_create_playlist)();
                                            close = true;
                                        }
                                        if ui.button(tr!(Msg::SDA82BB90A6E11970)).clicked() {
                                            (self.on_create_smart_playlist)();
                                            close = true;
                                        }
                                    });
                                    popup_rect = Some(ui.min_rect());
                                });

                            let clicked_elsewhere = ui.input(|i| i.pointer.any_click())
                                && !plus_resp.hovered()
                                && !popup_rect
                                    .map(|r| ui.rect_contains_pointer(r))
                                    .unwrap_or(false);
                            if close || clicked_elsewhere {
                                ui.ctx().data_mut(|d| d.insert_temp(plus_id, false));
                            }
                        }
                    });
                });
            }

            ui.add_space(4.0);

            // 4. Playlist Special Items with Colored Badges
            self.render_playlist_badge_item(
                ui,
                NavItem::Favorites,
                "Favorites",
                self.theme.accent_highlight,
            );
            self.render_playlist_badge_item(
                ui,
                NavItem::RecentlyPlayed,
                "Recently Played",
                self.theme.accent,
            );
            self.render_playlist_badge_item(
                ui,
                NavItem::MostPlayed,
                "Most Played",
                self.theme.accent_warm,
            );
            self.render_playlist_badge_item(
                ui,
                NavItem::RecentlyAdded,
                "Recently Added",
                self.theme.info,
            );

            // Merged User Custom Playlists and Smart Playlists
            if !self.playlists.is_empty() || !self.smart_playlists.is_empty() {
                ui.add_space(4.0);
                for pl in self.playlists {
                    self.render_user_playlist_item(ui, pl);
                }
                for sp in self.smart_playlists {
                    self.render_smart_playlist_item(ui, sp);
                }
            }

            // 5. Settings and Help are pinned to the bottom by the layout
            // (`SideBar::show_footer`), so they stay reachable no matter how
            // long the playlist list grows.
            ui.add_space(8.0);
        });
    }

    /// The bottom-anchored navigation footer. The layout renders this in its
    /// own bottom panel, outside the scrolling playlist column.
    pub fn show_footer(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.set_width(if self.rail {
                40.0
            } else {
                ui.available_width().max(120.0)
            });
            ui.spacing_mut().item_spacing = Vec2::new(0.0, if self.rail { 6.0 } else { 4.0 });
            self.render_nav_item(ui, NavItem::Settings, "Settings");
            self.render_nav_item(ui, NavItem::Help, "Help & Feedback");
        });
    }
}
