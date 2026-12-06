use crate::theme::Theme;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

#[derive(Default)]
pub struct WindowControlsResponse {
    pub close_requested: bool,
    pub minimize_requested: bool,
    pub maximize_requested: bool,
    pub theme_toggle_requested: bool,
}

/// The stable id of the search field.
///
/// It is fixed rather than derived from the layout so the app can move the
/// keyboard focus to it from a shortcut (`/` or `Ctrl+F`) without needing the
/// `Ui` that drew it.
pub fn search_input_id() -> egui::Id {
    egui::Id::unique("shadowplayer_search_input")
}

/// Renders the search bar that fills the top of the Center Column,
/// perfectly aligning its left edge with the Now Playing card and Songs table.
pub fn render_search_input(ui: &mut Ui, query: &mut String, theme: &Theme) -> bool {
    crate::components::search_field::search_field_with_id(
        ui,
        query,
        "Search songs, artists, albums, or playlists…",
        theme,
        crate::components::search_field::SEARCH_MAX_WIDTH,
        Some(search_input_id()),
    )
}

/// Renders the Theme toggle pill (Sun/Moon) + Window controls (—, □, ✕)
/// aligned at the top of the Right Column.
pub fn render_window_controls(ui: &mut Ui, theme: &Theme) -> WindowControlsResponse {
    let mut resp = WindowControlsResponse::default();
    let width = ui.available_width();

    ui.allocate_ui_with_layout(
        Vec2::new(width, 38.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // Theme Toggle Capsule (Sun / Moon) - Window controls removed as OS titlebar provides them
            let (toggle_rect, toggle_resp) =
                ui.allocate_exact_size(Vec2::new(56.0, 28.0), Sense::click());
            let painter = ui.painter_at(toggle_rect);

            if toggle_resp.clicked() {
                resp.theme_toggle_requested = true;
            }
            toggle_resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    if theme.is_light {
                        "Switch to the dark theme"
                    } else {
                        "Switch to the light theme"
                    },
                )
            });
            let _ = toggle_resp.on_hover_text(if theme.is_light {
                "Switch to the dark theme"
            } else {
                "Switch to the light theme"
            });

            // Capsule pill background
            painter.rect_filled(
                toggle_rect,
                CornerRadius::same(theme.radius_xl),
                theme.bg_input,
            );
            painter.rect_stroke(
                toggle_rect,
                CornerRadius::same(theme.radius_xl),
                Stroke::new(1.0_f32, theme.border_subtle),
                StrokeKind::Inside,
            );

            let sun_center = Pos2::new(toggle_rect.min.x + 14.0, toggle_rect.center().y);
            let moon_center = Pos2::new(toggle_rect.max.x - 14.0, toggle_rect.center().y);
            let sun_rect = Rect::from_center_size(sun_center, Vec2::new(14.0, 14.0));
            let moon_rect = Rect::from_center_size(moon_center, Vec2::new(14.0, 14.0));

            if theme.is_light {
                // Active light mode: glowing sun circle on left
                painter.circle_filled(sun_center, 11.0, theme.sun_accent);
                crate::components::icons::draw_sun(
                    ui,
                    sun_rect,
                    crate::theme::on_fill(theme.sun_accent),
                );
                crate::components::icons::draw_moon(ui, moon_rect, theme.text_muted);
            } else {
                // Sun icon (dim) on left
                crate::components::icons::draw_sun(ui, sun_rect, theme.text_muted);

                // Active dark mode Moon with glowing jade circle on right
                painter.circle_filled(moon_center, 11.0, theme.accent);
                crate::components::icons::draw_moon(
                    ui,
                    moon_rect,
                    crate::theme::on_fill(theme.accent),
                );
            }
        },
    );

    resp
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopbarAction {
    Queue,
    Theme,
    MiniPlayer,
}

/// A compact top-bar action button shared by the full and narrow layouts.
pub fn render_action_button(
    ui: &mut Ui,
    action: TopbarAction,
    active: bool,
    theme: &Theme,
    tooltip: &str,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let clicked = response.clicked();
    let hover_t = ui.ctx().animate_bool_with_time(
        response.id.with("topbar_hover"),
        response.hovered(),
        theme.motion_time(0.12),
    );
    let active_t = ui.ctx().animate_bool_with_time(
        response.id.with("topbar_active"),
        active,
        theme.motion_time(0.14),
    );

    let fill = if active {
        crate::theme::lerp_color(Color32::TRANSPARENT, theme.bg_card_active, active_t)
    } else {
        crate::theme::lerp_color(Color32::TRANSPARENT, theme.bg_card_hover, hover_t)
    };
    if fill.a() > 0 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme.radius_md), fill);
    }

    let color = if active {
        crate::theme::lerp_color(theme.text_muted, theme.accent_highlight, active_t)
    } else {
        crate::theme::lerp_color(theme.text_muted, theme.text_primary, hover_t)
    };
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(17.0));
    match action {
        TopbarAction::Queue => crate::components::icons::draw_list_icon(ui, icon, color),
        TopbarAction::Theme => {
            if theme.is_light {
                crate::components::icons::draw_sun(ui, icon, color);
            } else {
                crate::components::icons::draw_moon(ui, icon, color);
            }
        }
        TopbarAction::MiniPlayer => {
            let p = ui.painter_at(rect);
            let outer = Rect::from_center_size(rect.center(), Vec2::new(20.0, 14.0));
            p.rect_stroke(
                outer,
                CornerRadius::same(theme.radius_xs),
                Stroke::new(1.3_f32, color),
                StrokeKind::Inside,
            );
            // Play triangle on left
            let play_left = outer.min.x + 3.5;
            let play_top = outer.center().y - 3.5;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(play_left, play_top),
                    Pos2::new(play_left + 4.5, outer.center().y),
                    Pos2::new(play_left, play_top + 7.0),
                ],
                color,
                Stroke::NONE,
            ));
            // Mini track seek/waveform lines on right
            let line_left = play_left + 7.0;
            let line_right = outer.max.x - 3.5;
            let cy = outer.center().y;
            p.line_segment(
                [
                    Pos2::new(line_left, cy - 2.0),
                    Pos2::new(line_right, cy - 2.0),
                ],
                Stroke::new(1.3_f32, color),
            );
            p.line_segment(
                [
                    Pos2::new(line_left, cy + 2.0),
                    Pos2::new(line_right - 3.0, cy + 2.0),
                ],
                Stroke::new(1.2_f32, color.gamma_multiply(0.6)),
            );
        }
    }

    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, tooltip)
    });
    let _ = response.on_hover_text(tooltip);
    clicked
}

/// What the main menu bar can ask the app to do. Mirrors the command
/// palette's reach: everything discoverable here is also in the palette,
/// but menus are the surface new users actually find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    ImportFiles,
    ImportFolder,
    AddStreamUrl,
    BackupLibrary,
    Nav(crate::components::sidebar::NavItem),
    ToggleTheme,
    ToggleQueuePanel,
    ToggleMiniPlayer,
    PlayPause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Mute,
    PureDirect,
    Quit,
}

/// Toggle states the menu bar renders as checkmarks.
#[derive(Debug, Clone, Copy, Default)]
pub struct MenuBarState {
    pub is_playing: bool,
    pub shuffle: bool,
    pub repeat_on: bool,
    pub muted: bool,
    pub bit_perfect: bool,
    pub queue_panel_visible: bool,
    pub mini_player: bool,
    pub is_light: bool,
}

/// The File / View / Playback / Help menu bar above the search row.
/// Returns the chosen action, if any item was activated this frame.
pub fn render_menu_bar(ui: &mut Ui, _theme: &Theme, state: &MenuBarState) -> Option<MenuAction> {
    use crate::components::sidebar::NavItem;
    let mut chosen: Option<MenuAction> = None;

    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button(tr!("File"), |ui| {
            if ui.button(tr!("Add a music folder")).clicked() {
                chosen = Some(MenuAction::ImportFolder);
                ui.close();
            }
            if ui.button(tr!("Import files…")).clicked() {
                chosen = Some(MenuAction::ImportFiles);
                ui.close();
            }
            if ui.button(tr!("Import a folder")).clicked() {
                chosen = Some(MenuAction::ImportFolder);
                ui.close();
            }
            if ui.button(tr!("Add a stream URL")).clicked() {
                chosen = Some(MenuAction::AddStreamUrl);
                ui.close();
            }
            ui.separator();
            if ui.button(tr!("Back up library")).clicked() {
                chosen = Some(MenuAction::BackupLibrary);
                ui.close();
            }
            ui.separator();
            if ui.button(tr!("Quit")).clicked() {
                chosen = Some(MenuAction::Quit);
                ui.close();
            }
        });

        ui.menu_button(tr!("View"), |ui| {
            for (item, label) in [
                (NavItem::Home, tr!("Songs")),
                (NavItem::Albums, tr!("Albums")),
                (NavItem::Artists, tr!("Artists")),
                (NavItem::Genres, tr!("Genres")),
                (NavItem::Folders, tr!("Folders")),
                (NavItem::Favorites, tr!("Favorites")),
                (NavItem::RecentlyPlayed, tr!("Recently played")),
                (NavItem::MostPlayed, tr!("Most played")),
                (NavItem::RecentlyAdded, tr!("Recently added")),
            ] {
                if ui.button(label).clicked() {
                    chosen = Some(MenuAction::Nav(item));
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .selectable_label(state.queue_panel_visible, tr!("Queue panel"))
                .clicked()
            {
                chosen = Some(MenuAction::ToggleQueuePanel);
                ui.close();
            }
            if ui
                .selectable_label(state.mini_player, tr!("Mini player"))
                .clicked()
            {
                chosen = Some(MenuAction::ToggleMiniPlayer);
                ui.close();
            }
            if ui
                .button(if state.is_light {
                    tr!("Switch to the dark theme")
                } else {
                    tr!("Switch to the light theme")
                })
                .clicked()
            {
                chosen = Some(MenuAction::ToggleTheme);
                ui.close();
            }
        });

        ui.menu_button(tr!("Playback"), |ui| {
            let play_pause = if state.is_playing {
                tr!("Pause")
            } else {
                tr!("Play")
            };
            if ui.button(play_pause).clicked() {
                chosen = Some(MenuAction::PlayPause);
                ui.close();
            }
            if ui.button(tr!("Next track")).clicked() {
                chosen = Some(MenuAction::Next);
                ui.close();
            }
            if ui.button(tr!("Previous track")).clicked() {
                chosen = Some(MenuAction::Previous);
                ui.close();
            }
            ui.separator();
            if ui.selectable_label(state.shuffle, tr!("Shuffle")).clicked() {
                chosen = Some(MenuAction::Shuffle);
                ui.close();
            }
            if ui
                .selectable_label(state.repeat_on, tr!("Repeat"))
                .clicked()
            {
                chosen = Some(MenuAction::Repeat);
                ui.close();
            }
            if ui.selectable_label(state.muted, tr!("Mute")).clicked() {
                chosen = Some(MenuAction::Mute);
                ui.close();
            }
            if ui
                .selectable_label(state.bit_perfect, tr!("Pure Direct"))
                .clicked()
            {
                chosen = Some(MenuAction::PureDirect);
                ui.close();
            }
        });

        ui.menu_button(tr!("Help"), |ui| {
            if ui.button(tr!("Settings")).clicked() {
                chosen = Some(MenuAction::Nav(NavItem::Settings));
                ui.close();
            }
            if ui.button(tr!("Help & manual")).clicked() {
                chosen = Some(MenuAction::Nav(NavItem::Help));
                ui.close();
            }
        });
    });

    chosen
}
