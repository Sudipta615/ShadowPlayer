//! One rule row: field/operator/value controls and the remove affordance.

use super::smart_field_label;
use crate::theme::Theme;
use domain::smart::{SmartField, SmartOp, SmartRule};
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, Vec2};

use super::smart_op_label;

pub(super) fn render_rule_row(
    ui: &mut egui::Ui,
    index: usize,
    rule: &mut SmartRule,
    theme: &Theme,
    draft_dirty: &mut bool,
    remove: &mut Option<usize>,
) {
    egui::Frame::NONE
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(CornerRadius::same(theme.radius_md))
        .inner_margin(Margin::symmetric(
            theme.space_md as i8,
            theme.space_sm as i8,
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);

                let total = ui.available_width();
                let field_w = (total * 0.32).clamp(92.0, 150.0);
                let op_w = (total * 0.28).clamp(84.0, 140.0);

                egui::ComboBox::from_id_salt(("sf", index))
                    .selected_text(smart_field_label(rule.field))
                    .width(field_w)
                    .show_ui(ui, |ui| {
                        for f in SmartField::ALL {
                            if ui
                                .selectable_value(&mut rule.field, f, smart_field_label(f))
                                .clicked()
                            {
                                // Keep the operator valid for the new field.
                                if !f.operators().contains(&rule.op) {
                                    rule.op =
                                        f.operators().first().copied().unwrap_or(SmartOp::Contains);
                                }
                                *draft_dirty = true;
                            }
                        }
                    });

                egui::ComboBox::from_id_salt(("so", index))
                    .selected_text(smart_op_label(rule.op))
                    .width(op_w)
                    .show_ui(ui, |ui| {
                        for op in rule.field.operators() {
                            if ui
                                .selectable_value(&mut rule.op, *op, smart_op_label(*op))
                                .clicked()
                            {
                                *draft_dirty = true;
                            }
                        }
                    });

                if rule.op.needs_value() {
                    let hint = if rule.field.is_date() {
                        tr!("days")
                    } else {
                        tr!("value")
                    };
                    let value_w = (ui.available_width() - 32.0).max(56.0);
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut rule.value)
                                .hint_text(hint)
                                .desired_width(value_w),
                        )
                        .changed()
                    {
                        *draft_dirty = true;
                    }
                } else {
                    ui.label(
                        egui::RichText::new(tr!("no value needed"))
                            .font(crate::theme::font(11.5))
                            .color(theme.text_muted),
                    );
                }

                let remove_resp = ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(tr!(Msg::SE0A34419921B022A))
                                .font(crate::theme::font(11.0))
                                .color(theme.text_muted),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(theme.radius_sm))
                        .min_size(Vec2::new(26.0, 24.0)),
                    )
                    .on_hover_text(tr!(Msg::S440FB245DF9F0819));
                if remove_resp.clicked() {
                    *remove = Some(index);
                }
            });
        });
}

/// "Add rule" reads as an action on the list, so it is a full-width, quiet
/// button rather than another filled control competing with the footer.
pub(super) fn add_rule_button(ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 30.0), egui::Sense::click());
    let hover_t = if resp.hovered() {
        ui.ctx().animate_bool_with_time(
            resp.id.with("add_rule_hover"),
            true,
            theme.motion_time(0.1),
        )
    } else {
        0.0
    };
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same(theme.radius_md),
        crate::theme::lerp_color(theme.bg_card, theme.bg_card_hover, hover_t),
        Stroke::new(1.0, crate::theme::with_alpha(theme.accent, 90)),
        egui::StrokeKind::Inside,
    );
    let color = crate::theme::lerp_color(theme.accent_highlight, theme.accent, hover_t);
    crate::components::icons::draw_plus_circle(
        ui,
        egui::Rect::from_center_size(
            egui::Pos2::new(rect.min.x + 20.0, rect.center().y),
            Vec2::splat(14.0),
        ),
        color,
    );
    let galley = ui.painter().layout_no_wrap(
        tr!("Add rule"),
        crate::theme::font(12.0),
        theme.text_primary,
    );
    painter.galley(
        egui::Pos2::new(rect.min.x + 32.0, rect.center().y - galley.size().y * 0.5),
        galley,
        theme.text_primary,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Add rule")));
    resp
}
