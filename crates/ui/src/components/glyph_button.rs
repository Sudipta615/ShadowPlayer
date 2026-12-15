//! Small glyph buttons with a real accessible name.
//!
//! A `×` painted on a 16 px button is a name only to a sighted user: the
//! accessibility tree announces the glyph itself. This keeps the visible
//! glyph and hands the tree the sentence it should read, plus the matching
//! tooltip for pointer users.

use eframe::egui::{self, Response, Ui};

/// A small button showing `glyph`, announced and tooltipped as `name`.
///
/// `name` must come from the catalogue (`tr!`), like every other user-facing
/// string.
pub fn small_button(ui: &mut Ui, glyph: &str, name: impl Into<String>) -> Response {
    let name = name.into();
    let enabled = ui.is_enabled();
    let response = ui.small_button(glyph).on_hover_text(name.as_str());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    response
}
