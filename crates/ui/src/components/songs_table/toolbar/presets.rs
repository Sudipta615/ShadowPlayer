//! Toolbar labels and the Columns preset menu.

use super::super::columns::{ColumnPreset, SongColumn};
use super::super::prefs::QuickFilter;
use super::super::SongsTableAction;
use crate::components::glyph_button;
use crate::theme::Theme;
use domain::models::SortField;
use eframe::egui::{self, CornerRadius, Ui};

/// The short name of a sort field, as shown on the sort pill.
pub(super) fn sort_field_label(field: SortField) -> String {
    match field {
        SortField::TrackNumber => tr!("Track"),
        SortField::Title => tr!("Title"),
        SortField::Artist => tr!("Artist"),
        SortField::Album => tr!("Album"),
        SortField::Duration => tr!("Duration"),
        SortField::DateAdded => tr!("Added"),
        SortField::Favorite => tr!("Favorites"),
        SortField::Rating => tr!("Rating"),
        SortField::Year => tr!("Year"),
        SortField::Genre => tr!("Genre"),
        SortField::PlayCount => tr!("Plays"),
        SortField::Bpm => tr!("BPM"),
        SortField::BitDepth => tr!("Bit Depth"),
        SortField::SampleRate => tr!("Sample Rate"),
    }
}

/// A one-line explanation of what a quick-filter chip does.
pub(super) fn quick_filter_tooltip(filter: QuickFilter) -> String {
    match filter {
        QuickFilter::All => tr!("Show every track"),
        QuickFilter::ForYou => {
            tr!("A local mix that learns from what you play, skip, like and rate")
        }
        QuickFilter::Lossless => tr!("Show only lossless tracks (FLAC, ALAC, WAV, DSD…)"),
        QuickFilter::HiRes => tr!("Show only Hi-Res tracks (above 48 kHz or 1000 kbps)"),
        QuickFilter::Favorites => tr!("Show only tracks you have favorited"),
        QuickFilter::Played => tr!("Show only tracks you have played before"),
        QuickFilter::Rating => tr!("Show only tracks with at least one star"),
    }
}

/// The "Columns" menu: load a saved layout, reorder columns, and save the
/// current arrangement as a new preset.
pub(super) fn render_column_preset_menu(
    ui: &mut Ui,
    column_preset: &ColumnPreset,
    column_preset_names: &[String],
    active_preset: usize,
    preset_name_draft: &mut String,
    theme: &Theme,
    action: &mut SongsTableAction,
) {
    ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.weak_bg_fill = theme.bg_pill;
        ui.visuals_mut().widgets.inactive.bg_fill = theme.bg_pill;
        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, theme.border_subtle);
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(theme.radius_md);
        ui.visuals_mut().widgets.hovered.weak_bg_fill = theme.bg_card_hover;
        ui.visuals_mut().widgets.hovered.bg_fill = theme.bg_card_hover;
        ui.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::new(1.0, theme.border_subtle);
        ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(theme.radius_md);
        ui.visuals_mut().widgets.open.weak_bg_fill = theme.bg_card_active;
        ui.visuals_mut().widgets.open.bg_fill = theme.bg_card_active;
        ui.visuals_mut().widgets.open.bg_stroke = egui::Stroke::new(1.0, theme.accent);
        ui.visuals_mut().widgets.open.corner_radius = CornerRadius::same(theme.radius_md);

        ui.menu_button(
            egui::RichText::new(tr!("Columns"))
                .font(crate::theme::font(11.5))
                .color(theme.text_secondary),
            |ui| {
                ui.set_min_width(240.0);
                for (idx, name) in column_preset_names.iter().enumerate() {
                    if ui.selectable_label(idx == active_preset, name).clicked() {
                        action.select_column_preset = Some(idx);
                        ui.close();
                    }
                }

                ui.separator();
                ui.label(
                    egui::RichText::new(tr!("Column order"))
                        .font(crate::theme::font(11.0))
                        .strong()
                        .color(theme.text_muted),
                );

                let mut edited = column_preset.clone();
                let mut changed = false;
                let count = edited.columns.len();
                for (idx, column) in edited.columns.clone().iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(column.label())
                                .font(crate::theme::font(11.5))
                                .color(theme.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if idx > 0
                                && glyph_button::small_button(ui, "×", tr!("Remove")).clicked()
                            {
                                edited.columns.remove(idx);
                                edited.weights.remove(idx);
                                changed = true;
                            }
                            if idx + 1 < count
                                && glyph_button::small_button(ui, "↓", tr!("Move down")).clicked()
                            {
                                edited.move_column(idx, idx + 1);
                                changed = true;
                            }
                            if idx > 0
                                && glyph_button::small_button(ui, "↑", tr!("Move up")).clicked()
                            {
                                edited.move_column(idx, idx - 1);
                                changed = true;
                            }
                        });
                    });
                }

                let missing: Vec<SongColumn> = SongColumn::OPTIONAL
                    .iter()
                    .copied()
                    .filter(|column| !edited.columns.contains(column))
                    .collect();
                if !missing.is_empty() {
                    ui.menu_button(tr!("Add column"), |ui| {
                        for column in missing {
                            if ui.button(column.label()).clicked() {
                                edited.columns.push(column);
                                edited.weights.push(column.default_weight());
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                }

                if changed {
                    action.column_preset_changed = Some(edited.clone().normalized());
                    action.column_preset_edited = true;
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(preset_name_draft)
                            .hint_text(tr!("Preset name"))
                            .desired_width(130.0),
                    );
                    if ui.button(tr!("Save as preset")).clicked() {
                        action.save_column_preset = Some(edited.clone().normalized());
                        ui.close();
                    }
                });
                if ui.button(tr!("Reset this preset")).clicked() {
                    let reset = ColumnPreset::factory(&column_preset.name).unwrap_or_else(|| {
                        ColumnPreset {
                            name: column_preset.name.clone(),
                            ..ColumnPreset::default()
                        }
                    });
                    action.column_preset_changed = Some(reset);
                    ui.close();
                }
                if column_preset_names.len() > 1 && ui.button(tr!("Delete preset")).clicked() {
                    action.delete_column_preset = true;
                    ui.close();
                }
            },
        );
    });
}
