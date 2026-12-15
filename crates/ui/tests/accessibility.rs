//! The accessibility tree of representative controls.
//!
//! The README claims that icon-only controls carry accessible names. That is
//! checked here against the real AccessKit tree egui produces, not against the
//! source text: a control that paints an icon and sets no `WidgetInfo` is an
//! unnamed node to a screen reader, and only the tree can tell the difference.

// A test binary's helpers are test code too; `allow-unwrap-in-tests` in
// clippy.toml only recognises `#[test]` functions and `#[cfg(test)]` modules.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use eframe::egui;
use ui::components::info_box::{render_info_icon_button, InfoBoxContent};
use ui::theme::Theme;

/// Render `build` headlessly and return the accessibility nodes of the frame.
fn accessibility_tree(
    mut build: impl FnMut(&mut egui::Ui),
) -> Vec<(egui::accesskit::Role, Option<String>)> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };

    // Two frames: the first establishes the context and fonts, the second
    // describes the controls in the AccessKit tree.
    let mut first = ctx.run_ui(input(), |_| {});
    first.textures_delta.clear();
    let mut output = ctx.run_ui(input(), |ui| build(ui));
    // The harness has no renderer to apply the font texture to; dropping the
    // delta without clearing it panics by design.
    output.textures_delta.clear();

    let update = output
        .platform_output
        .accesskit_update
        .expect("egui produced an AccessKit tree update");
    update
        .nodes
        .into_iter()
        .map(|(_, node)| (node.role(), node.label().map(str::to_owned)))
        .collect()
}

/// An icon-only button is named in the tree, after the thing it explains.
#[test]
fn the_icon_only_info_button_is_named_in_the_accessibility_tree() {
    let content = InfoBoxContent {
        title: "Bit-perfect output",
        subtitle: "",
        description: "",
        technical_note: "",
        recommendation: "",
    };
    let theme = Theme::default();

    let nodes = accessibility_tree(|ui| {
        render_info_icon_button(ui, "accessibility-test-info", &content, &theme);
    });

    let buttons: Vec<&(egui::accesskit::Role, Option<String>)> = nodes
        .iter()
        .filter(|(role, _)| *role == egui::accesskit::Role::Button)
        .collect();
    assert!(
        !buttons.is_empty(),
        "the info icon is a button in the tree, got {nodes:?}"
    );
    for (_, label) in &buttons {
        assert!(
            label
                .as_deref()
                .is_some_and(|label| !label.trim().is_empty()),
            "every button node is named, found an unnamed one in {buttons:?}"
        );
    }
    assert!(
        buttons.iter().any(|(_, label)| label
            .as_deref()
            .is_some_and(|label| label.contains("Bit-perfect output"))),
        "the info button is named after its content, got {buttons:?}"
    );
}

/// A glyph button carries its sentence, not its glyph, into the tree.
#[test]
fn a_glyph_button_is_named_by_its_sentence() {
    let nodes = accessibility_tree(|ui| {
        ui::components::glyph_button::small_button(ui, "×", "Remove");
    });

    let buttons: Vec<&(egui::accesskit::Role, Option<String>)> = nodes
        .iter()
        .filter(|(role, _)| *role == egui::accesskit::Role::Button)
        .collect();
    assert!(
        buttons
            .iter()
            .any(|(_, label)| label.as_deref() == Some("Remove")),
        "the button is named by its sentence, got {buttons:?}"
    );
    assert!(
        !buttons
            .iter()
            .any(|(_, label)| label.as_deref() == Some("×")),
        "the glyph itself is not the name, got {buttons:?}"
    );
}
