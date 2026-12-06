//! Shared form widgets for the smart-playlist editor: cards, headings,
//! labelled rows, the match summary, and the widget palette.

use crate::theme::Theme;
use domain::models::Track;
use eframe::egui::{self, CornerRadius, Margin, Stroke, Vec2};

/// The live answer to "what will this match?".
pub(super) fn render_match_summary(ui: &mut egui::Ui, matches: &[Track], theme: &Theme) {
    let dot = if matches.is_empty() {
        theme.warning_yellow
    } else {
        theme.bit_perfect_green
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 3.0, dot);
        ui.label(
            egui::RichText::new(if matches.is_empty() {
                tr!("No tracks match yet.")
            } else {
                tr_args!("{n} tracks match", "n" => matches.len())
            })
            .font(crate::theme::font(12.5))
            .strong()
            .color(theme.text_primary),
        );

        // A couple of real titles prove the rule is doing what it says, without
        // turning the footer into a 100-row list nobody scrolls.
        let sample = matches
            .iter()
            .take(2)
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        if !sample.is_empty() {
            ui.label(
                egui::RichText::new(format!(
                    "{} · {sample}",
                    if matches.len() > 2 { "…" } else { "" }
                ))
                .font(crate::theme::font(11.0))
                .color(theme.text_muted),
            );
        }
    });
}

pub(super) fn card(ui: &mut egui::Ui, theme: &Theme, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(theme.bg_app)
        .stroke(Stroke::new(1.0, theme.border_card))
        .corner_radius(CornerRadius::same(theme.radius_lg))
        .inner_margin(Margin::symmetric(
            theme.space_xl as i8,
            theme.space_lg as i8,
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_sm);
            add_contents(ui);
        });
}

pub(super) fn section_heading(ui: &mut egui::Ui, text: String, theme: &Theme) {
    ui.label(
        egui::RichText::new(text)
            .font(crate::theme::font(12.5))
            .strong()
            .color(theme.text_primary),
    );
}

/// A label column of fixed width plus the control, so repeated rows line up
/// instead of nudging apart with label length.
pub(super) fn labelled_row(
    ui: &mut egui::Ui,
    label: String,
    theme: &Theme,
    label_w: f32,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);
        ui.allocate_ui_with_layout(
            Vec2::new(label_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(label)
                        .font(crate::theme::font(12.0))
                        .color(theme.text_secondary),
                );
            },
        );
        add_control(ui);
    });
}

/// Apply the app's form-widget palette to combo boxes and text fields.
pub(super) fn theme_form_widgets(ui: &mut egui::Ui, theme: &Theme) {
    ui.visuals_mut().widgets.inactive.weak_bg_fill = theme.bg_input;
    ui.visuals_mut().widgets.inactive.bg_fill = theme.bg_input;
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, theme.border_input);
    ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(theme.radius_md);
    ui.visuals_mut().widgets.hovered.weak_bg_fill = theme.bg_card_hover;
    ui.visuals_mut().widgets.hovered.bg_fill = theme.bg_card_hover;
    ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0, theme.accent);
    ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(theme.radius_md);
    ui.visuals_mut().widgets.open.weak_bg_fill = theme.bg_card_active;
    ui.visuals_mut().widgets.open.bg_fill = theme.bg_card_active;
    ui.visuals_mut().widgets.open.bg_stroke = Stroke::new(1.0, theme.accent);
    ui.visuals_mut().widgets.open.corner_radius = CornerRadius::same(theme.radius_md);
}
