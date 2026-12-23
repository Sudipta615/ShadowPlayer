//! Linux window decorations shared by Wayland and X11.
use crate::{components::icons, theme::Theme};
use eframe::egui::{
    self, vec2, CursorIcon, Pos2, Rect, ResizeDirection as Direction, Sense, Stroke, Ui, Vec2,
    ViewportCommand as Command,
};

pub(super) const HEIGHT: f32 = 36.0;
const BUTTON: f32 = 40.0;
const EDGE: f32 = 5.0;

pub(in crate::app) fn show(ui: &mut Ui, theme: &Theme) {
    let (fullscreen, maximized) = ui.ctx().input(|i| {
        (
            i.viewport().fullscreen == Some(true),
            i.viewport().maximized == Some(true),
        )
    });
    if fullscreen {
        return;
    }
    let bounds = ui.available_rect_before_wrap();
    let edge = if maximized { 0.0 } else { EDGE };
    egui::Panel::top("window_title")
        .exact_size(HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(theme.bg_sidebar))
        .show(ui, |ui| {
            let bar = ui.max_rect();
            let mut drag = bar;
            drag.max.x -= 3.0 * BUTTON + edge;
            drag.min += Vec2::splat(edge);
            let response = ui.interact(drag, ui.scope_id().with("move"), Sense::click_and_drag());
            if response.double_clicked() {
                ui.ctx().send_viewport_cmd(Command::Maximized(!maximized));
            } else if response.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(Command::StartDrag);
            }

            let painter = ui.painter();
            painter.hline(
                bar.x_range(),
                bar.bottom() - 0.5,
                Stroke::new(1.0, theme.border_subtle),
            );
            let text = painter.layout_no_wrap(
                "ShadowPlayer".into(),
                crate::theme::font(13.0),
                theme.text_secondary,
            );
            let center = if bar.width() < 400.0 {
                drag.center()
            } else {
                bar.center()
            };
            let start = center - vec2((text.size().x + 22.0) / 2.0, 0.0);
            icons::draw_music_note(
                ui,
                Rect::from_center_size(start + vec2(8.0, 0.0), Vec2::splat(16.0)),
                theme.accent_highlight,
            );
            painter.galley(
                start + vec2(22.0, -text.size().y / 2.0),
                text,
                theme.text_secondary,
            );

            for (index, (label, command)) in [
                (tr!("Minimize"), Command::Minimized(true)),
                (
                    if maximized {
                        tr!("Restore window")
                    } else {
                        tr!("Maximize")
                    },
                    Command::Maximized(!maximized),
                ),
                (tr!("Close"), Command::Close),
            ]
            .into_iter()
            .enumerate()
            {
                let center =
                    Pos2::new(drag.right() + (index as f32 + 0.5) * BUTTON, bar.center().y);
                let rect = Rect::from_center_size(center, vec2(BUTTON, HEIGHT - 2.0 * edge));
                let response = ui.interact(rect, ui.scope_id().with(index), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone())
                });
                let active = response.hovered() || response.has_focus();
                let color = if active {
                    let tint = if index == 2 {
                        theme.destructive
                    } else {
                        theme.accent_highlight
                    };
                    painter.rect_filled(
                        Rect::from_center_size(center, vec2(34.0, 26.0)),
                        theme.radius_md,
                        tint.gamma_multiply(0.16),
                    );
                    tint
                } else {
                    theme.text_secondary
                };
                let icon = Rect::from_center_size(center, Vec2::splat(16.0));
                match index {
                    0 => icons::draw_window_min(ui, icon, color),
                    1 if maximized => {
                        let square = icon.shrink(3.0);
                        let stroke = Stroke::new(1.4, color);
                        painter.rect_stroke(
                            square.translate(vec2(1.5, -1.5)),
                            2,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        let front = square.translate(vec2(-1.5, 1.5));
                        painter.rect_filled(front, 2, theme.bg_sidebar);
                        painter.rect_stroke(front, 2, stroke, egui::StrokeKind::Inside);
                    }
                    1 => icons::draw_window_max(ui, icon, color),
                    _ => icons::draw_window_close(ui, icon, color),
                }
                if response.on_hover_text(label).clicked() {
                    ui.ctx().send_viewport_cmd(command);
                }
            }
        });
    if !maximized {
        let (pointer, pressed) = ui
            .ctx()
            .input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
        if let Some((dir, cursor)) = pointer.and_then(|p| resize_edge(bounds, p)) {
            ui.ctx().set_cursor_icon(cursor);
            if pressed {
                ui.ctx().send_viewport_cmd(Command::BeginResize(dir));
            }
        }
    }
}

fn resize_edge(rect: Rect, p: Pos2) -> Option<(Direction, CursorIcon)> {
    use Direction::*;
    if !rect.contains(p) || rect.shrink(EDGE).contains(p) {
        return None;
    }
    let corner = EDGE * 2.0;
    let x = p.x - rect.left();
    let y = p.y - rect.top();
    let left = x < corner;
    let right = x > rect.width() - corner;
    let top = y < corner;
    let bottom = y > rect.height() - corner;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        _ => (South, CursorIcon::ResizeVertical),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_controls_work_at_mini_and_desktop_widths() {
        for width in [320.0, 1319.0] {
            for (offset, maximized, expected) in [
                (105.0, false, Command::Minimized(true)),
                (65.0, false, Command::Maximized(true)),
                (60.0, true, Command::Maximized(false)),
                (25.0, false, Command::Close),
            ] {
                let ctx = egui::Context::default();
                let pos = Pos2::new(width - offset, 18.0);
                let frame = |pressed: Option<bool>| {
                    let mut input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 146.0))),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .maximized = Some(maximized);
                    input.events.push(egui::Event::PointerMoved(pos));
                    if let Some(pressed) = pressed {
                        input.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        });
                    }
                    let mut output = ctx.run_ui(input, |ui| {
                        show(ui, &Theme::dark());
                        assert_eq!(ui.available_rect_before_wrap().top(), HEIGHT);
                    });
                    output.textures_delta.clear();
                    output.viewport_output[&egui::ViewportId::ROOT]
                        .commands
                        .clone()
                };
                frame(None);
                frame(Some(true));
                assert!(frame(Some(false)).contains(&expected), "{expected:?}");
            }
        }
    }
}
