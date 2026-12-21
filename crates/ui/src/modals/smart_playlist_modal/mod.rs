//! Rule-based "smart playlist" manager: compose a saved query and watch it match
//! the library live.
//!
//! Façade: state/actions, label helpers, and the editor shell live here;
//! rule rows (`rules`) and shared form widgets (`widgets`) are submodules.
//!
//! The editor is a single vertical form rather than a saved-list sidebar plus a
//! cramped rule strip: a rule row now has room for three readable controls, the
//! match mode is a visible choice instead of two plain text links, and the
//! primary action sits in a footer the user can always reach.

use domain::ids::PlaylistId;
use domain::models::Track;
use domain::smart::{SmartField, SmartOp, SmartPlaylist, SmartRule};
use eframe::egui::{self, CornerRadius, Stroke, Vec2};

use crate::theme::Theme;

/// Localized display label for a smart-rule field. The domain label stays
/// the English source key; the editor renders the catalogue translation.
pub(crate) fn smart_field_label(field: SmartField) -> String {
    match field {
        SmartField::Title => tr!("Title"),
        SmartField::Artist => tr!("Artist"),
        SmartField::Album => tr!("Album"),
        SmartField::Genre => tr!("Genre"),
        SmartField::Year => tr!("Year"),
        SmartField::Duration => tr!("Duration (s)"),
        SmartField::PlayCount => tr!("Play Count"),
        SmartField::Favorite => tr!("Favorite"),
        SmartField::Added => tr!("Date Added"),
        SmartField::LastPlayed => tr!("Last Played"),
        SmartField::Format => tr!("Format"),
        SmartField::SampleRate => tr!("Sample Rate"),
        SmartField::Lossless => tr!("Lossless"),
        SmartField::SkipCount => tr!("Skip count"),
        SmartField::Rating => tr!("Rating"),
        SmartField::HasLyrics => tr!("Has Lyrics"),
        SmartField::NeverPlayed => tr!("Never Played"),
        SmartField::BitDepth => tr!("Bit Depth"),
        SmartField::Bpm => tr!("BPM"),
        SmartField::Bitrate => tr!("Bitrate (kbps)"),
        SmartField::Channels => tr!("Channels"),
        SmartField::FileSize => tr!("File Size (bytes)"),
        SmartField::TrackNumber => tr!("Track Number"),
        SmartField::DiscNumber => tr!("Disc Number"),
    }
}

/// Localized display label for a smart-rule operator.
pub(crate) fn smart_op_label(op: SmartOp) -> String {
    match op {
        SmartOp::Contains => tr!("contains"),
        SmartOp::NotContains => tr!("does not contain"),
        SmartOp::Equals => tr!("is"),
        SmartOp::NotEquals => tr!("is not"),
        SmartOp::GreaterThan => tr!("is greater than"),
        SmartOp::LessThan => tr!("is less than"),
        SmartOp::InLastDays => tr!("in the last (days)"),
        SmartOp::NotInLastDays => tr!("not in the last (days)"),
        SmartOp::IsTrue => tr!("is yes"),
        SmartOp::IsFalse => tr!("is no"),
        SmartOp::IsEmpty => tr!("is empty"),
        SmartOp::IsNotEmpty => tr!("is not empty"),
    }
}

/// Localized label for a smart-refresh policy.
pub(crate) fn smart_policy_label(policy: domain::smart::SmartRefreshPolicy) -> String {
    match policy {
        domain::smart::SmartRefreshPolicy::LibraryChange => tr!("When the library changes"),
        domain::smart::SmartRefreshPolicy::Interval => tr!("On a timer"),
        domain::smart::SmartRefreshPolicy::Manual => tr!("Only when I ask"),
    }
}

/// Localized description for a smart-refresh policy.
pub(crate) fn smart_policy_description(policy: domain::smart::SmartRefreshPolicy) -> String {
    match policy {
        domain::smart::SmartRefreshPolicy::LibraryChange => {
            tr!("Re-evaluate the smart playlists after every scan")
        }
        domain::smart::SmartRefreshPolicy::Interval => {
            tr!("Re-evaluate the smart playlists every few minutes")
        }
        domain::smart::SmartRefreshPolicy::Manual => {
            tr!("Keep the last result until you press Refresh")
        }
    }
}

/// State for the floating smart-playlist editor window.
pub struct SmartPlaylistEditorState {
    pub is_open: bool,
    /// The definition currently being edited (never `None` while open).
    pub draft: SmartPlaylist,
    /// `true` when the draft is not yet persisted (shows "Create" instead of
    /// "Save", and enables Delete only for existing definitions).
    pub is_new: bool,
    /// Set whenever a widget changes the draft, so the caller re-evaluates.
    pub draft_dirty: bool,
    /// Whether the editor was open last frame; parks keyboard focus in
    /// the name field on the first frame only.
    was_open: bool,
}

impl Default for SmartPlaylistEditorState {
    fn default() -> Self {
        Self {
            is_open: false,
            draft: SmartPlaylist::draft(PlaylistId::new()),
            is_new: true,
            draft_dirty: false,
            was_open: false,
        }
    }
}

impl SmartPlaylistEditorState {
    /// Open the editor on a brand-new definition.
    pub fn open_new(&mut self) {
        self.draft = SmartPlaylist::draft(PlaylistId::new());
        self.is_new = true;
        self.is_open = true;
        self.draft_dirty = true;
    }

    /// Open the editor on an existing definition.
    pub fn open_existing(&mut self, sp: &SmartPlaylist) {
        self.draft = sp.clone();
        self.is_new = false;
        self.is_open = true;
        self.draft_dirty = true;
    }
}

/// What the caller should persist after the window closes.
#[derive(Default)]
pub struct SmartPlaylistActions {
    pub save: Option<SmartPlaylist>,
    pub delete: Option<PlaylistId>,
    /// The user asked to open a different playlist for editing.
    pub open: Option<PlaylistId>,
}

/// Floating smart-playlist editor.
pub fn show_smart_playlist_editor(
    ctx: &egui::Context,
    state: &mut SmartPlaylistEditorState,
    playlists: &[SmartPlaylist],
    matches: &[Track],
    theme: &Theme,
) -> SmartPlaylistActions {
    let mut actions = SmartPlaylistActions::default();
    if !state.is_open {
        state.was_open = false;
        return actions;
    }
    let first_frame = !state.was_open;
    state.was_open = true;

    let mut is_open = state.is_open;
    // The app's minimum window is 640 px wide; a fixed 640 px modal would be
    // clipped there. Clamp to the viewport the way the other dialogs do.
    let screen = crate::dialog::viewport_rect(ctx);
    let width = 620.0_f32.min((screen.width() - 48.0).max(320.0));
    let title = tr!(Msg::SDA82BB90A6E11970);

    let mut cancel = false;
    let closed =
        crate::dialog::show_modal_scrollable(ctx, "smart_playlist", &title, width, theme, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_md);
            theme_form_widgets(ui, theme);

            ui.label(
                egui::RichText::new(tr!(
                    "Rules match the library live — nothing is written until you save."
                ))
                .font(crate::theme::font(11.8))
                .color(theme.text_muted),
            );

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(theme.space_sm);
                if state.is_new
                    && state.draft.name.is_empty()
                    && state.draft.rules.len() == 1
                    && state.draft.rules[0].field == SmartField::Artist
                    && state.draft.rules[0].value.is_empty()
                {
                    for (name, field, op, value, sort) in [
                        (
                            tr!("Never Played"),
                            SmartField::NeverPlayed,
                            SmartOp::IsTrue,
                            "",
                            SmartField::Added,
                        ),
                        (
                            tr!("Rating") + " ★★★★+",
                            SmartField::Rating,
                            SmartOp::GreaterThan,
                            "3",
                            SmartField::Rating,
                        ),
                        (
                            tr!("Date Added") + " · 30d",
                            SmartField::Added,
                            SmartOp::InLastDays,
                            "30",
                            SmartField::Added,
                        ),
                        (
                            tr!("Lossless") + " · Top 50",
                            SmartField::Lossless,
                            SmartOp::IsTrue,
                            "",
                            SmartField::PlayCount,
                        ),
                    ] {
                        if ui.button(&name).clicked() {
                            state.draft.name = name;
                            state.draft.rules = vec![SmartRule {
                                field,
                                op,
                                value: value.into(),
                            }];
                            state.draft.sort_by = Some(sort);
                            state.draft.sort_desc = true;
                            state.draft.limit_count = (field == SmartField::Lossless).then_some(50);
                            state.draft_dirty = true;
                        }
                    }
                } else if !state.is_new && ui.button(tr!("Duplicate playlist")).clicked() {
                    state.draft.id = PlaylistId::new();
                    state.draft.name.push_str(" (2)");
                    state.draft.created_at = 0;
                    state.draft.updated_at = 0;
                    state.is_new = true;
                    state.draft_dirty = true;
                }
            });
            let validation = state.draft.validation_error();
            let can_save = !state.draft.name.trim().is_empty() && validation.is_none();

            // ── Details ───────────────────────────────────────────────
            card(ui, theme, |ui| {
                section_heading(ui, tr!("Details"), theme);

                labelled_row(ui, tr!("Name"), theme, 64.0, |ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut state.draft.name)
                            .hint_text(tr!(Msg::S9D8617B1A686A83D))
                            .desired_width(ui.available_width()),
                    );
                    if first_frame {
                        edit.request_focus();
                    }
                    if edit.changed() {
                        state.draft_dirty = true;
                    }
                });

                ui.add_space(theme.space_xs);

                let mut match_all = state.draft.match_all;
                let all_rules = tr!("All rules");
                let any_rule = tr!("Any rule");
                labelled_row(ui, tr!("Match:"), theme, 64.0, |ui| {
                    if crate::components::settings_tab::segment_picker(
                        ui,
                        &mut match_all,
                        &[(true, all_rules.as_str()), (false, any_rule.as_str())],
                        theme,
                    ) {
                        state.draft.match_all = match_all;
                        state.draft_dirty = true;
                    }
                    ui.label(
                        egui::RichText::new(if match_all {
                            tr!("every rule must be true")
                        } else {
                            tr!("one rule is enough")
                        })
                        .font(crate::theme::font(11.0))
                        .color(theme.text_muted),
                    );
                });

                if let Some(message) = validation
                    .as_ref()
                    .filter(|_| !state.is_new || !state.draft.name.trim().is_empty())
                {
                    ui.add_space(theme.space_xs);
                    ui.label(
                        egui::RichText::new(message)
                            .font(crate::theme::font(11.5))
                            .color(theme.destructive),
                    )
                    .on_hover_text(tr!(Msg::SABE7A4AB105B00FD));
                }
            });

            // ── Rules ─────────────────────────────────────────────────
            card(ui, theme, |ui| {
                ui.horizontal(|ui| {
                    section_heading(ui, tr!("Rules"), theme);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if state.draft.rules.len() == 1 {
                                tr!("1 rule")
                            } else {
                                tr_args!("{n} rules","n"=>state.draft.rules.len())
                            })
                            .font(crate::theme::font(11.0))
                            .color(theme.text_muted),
                        );
                    });
                });

                if state.draft.rules.is_empty() {
                    ui.label(
                        egui::RichText::new(tr!("No rules yet — every track matches."))
                            .font(crate::theme::font(11.8))
                            .color(theme.text_muted),
                    );
                } else {
                    let mut remove: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .id_salt("smart_rules")
                        .auto_shrink([false, true])
                        .max_height(228.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_sm);
                            for (i, rule) in state.draft.rules.iter_mut().enumerate() {
                                render_rule_row(
                                    ui,
                                    i,
                                    rule,
                                    theme,
                                    &mut state.draft_dirty,
                                    &mut remove,
                                );
                            }
                        });
                    if let Some(i) = remove {
                        state.draft.rules.remove(i);
                        state.draft_dirty = true;
                    }
                }

                ui.add_space(theme.space_xs);
                if add_rule_button(ui, theme).clicked() {
                    state.draft.rules.push(SmartRule::new(SmartField::Artist));
                    state.draft_dirty = true;
                }
            });

            // ── Order & limit ─────────────────────────────────────────
            card(ui, theme, |ui| {
                section_heading(ui, tr!("Order & limit"), theme);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);
                    let mut limited = state.draft.limit_count.is_some();
                    if crate::components::settings_tab::toggle_switch(ui, &mut limited, theme) {
                        state.draft.limit_count = if limited { Some(50) } else { None };
                        state.draft_dirty = true;
                    }
                    ui.label(
                        egui::RichText::new(tr!("Limit to"))
                            .font(crate::theme::font(12.0))
                            .color(theme.text_secondary),
                    );
                    if let Some(n) = state.draft.limit_count.as_mut() {
                        if ui
                            .add(egui::DragValue::new(n).range(1..=10_000).speed(1.0))
                            .changed()
                        {
                            state.draft_dirty = true;
                        }
                        ui.label(
                            egui::RichText::new(tr!("tracks"))
                                .font(crate::theme::font(11.5))
                                .color(theme.text_muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(tr!("no limit"))
                                .font(crate::theme::font(11.5))
                                .color(theme.text_muted),
                        );
                    }
                });

                ui.add_space(theme.space_xs);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);
                    ui.label(
                        egui::RichText::new(tr!("Sort by"))
                            .font(crate::theme::font(12.0))
                            .color(theme.text_secondary),
                    );
                    let default_sort = tr!("(default)");
                    let label = state
                        .draft
                        .sort_by
                        .map(smart_field_label)
                        .unwrap_or(default_sort);
                    egui::ComboBox::from_id_salt("smart_sort")
                        .selected_text(label)
                        .width(132.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(state.draft.sort_by.is_none(), tr!("(default)"))
                                .clicked()
                            {
                                state.draft.sort_by = None;
                                state.draft_dirty = true;
                            }
                            for f in SmartField::ALL {
                                if ui
                                    .selectable_label(
                                        state.draft.sort_by == Some(f),
                                        smart_field_label(f),
                                    )
                                    .clicked()
                                {
                                    state.draft.sort_by = Some(f);
                                    state.draft_dirty = true;
                                }
                            }
                        });

                    let enabled = state.draft.sort_by.is_some();
                    ui.add_enabled_ui(enabled, |ui| {
                        let mut ascending = !state.draft.sort_desc;
                        let asc = tr!("Ascending");
                        let desc = tr!("Descending");
                        if crate::components::settings_tab::segment_picker(
                            ui,
                            &mut ascending,
                            &[(true, asc.as_str()), (false, desc.as_str())],
                            theme,
                        ) {
                            state.draft.sort_desc = !ascending;
                            state.draft_dirty = true;
                        }
                    });
                });
            });

            // ── Live match summary ────────────────────────────────────
            render_match_summary(ui, matches, theme);

            ui.add_space(theme.space_xs);
            ui.separator();
            ui.add_space(theme.space_xs);

            // ── Footer ────────────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, theme.space_sm);

                // Switching definitions is a secondary action; it stays on the
                // left so it cannot be mistaken for "save".
                let current = if state.is_new {
                    tr!("New playlist")
                } else {
                    state.draft.name.clone()
                };
                egui::ComboBox::from_id_salt("smart_open_existing")
                    .selected_text(current)
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.is_new, tr!("New playlist"))
                            .clicked()
                            && !state.is_new
                        {
                            state.open_new();
                        }
                        for sp in playlists {
                            let selected = !state.is_new && state.draft.id == sp.id;
                            if ui.selectable_label(selected, sp.name.clone()).clicked() && !selected
                            {
                                actions.open = Some(sp.id);
                            }
                        }
                    });

                if !state.is_new {
                    let delete = egui::Button::new(
                        egui::RichText::new(tr!(Msg::SDC673E73B5C13AEA))
                            .font(crate::theme::font(11.5))
                            .color(theme.destructive),
                    )
                    .fill(theme.bg_pill)
                    .stroke(Stroke::new(1.0, theme.border_subtle))
                    .corner_radius(CornerRadius::same(theme.radius_md));
                    if ui.add(delete).clicked() {
                        actions.delete = Some(state.draft.id);
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let primary_label = if state.is_new {
                        tr!("Create")
                    } else {
                        tr!("Save")
                    };
                    let primary = egui::Button::new(
                        egui::RichText::new(primary_label)
                            .font(crate::theme::font(12.0))
                            .strong()
                            .color(if can_save {
                                crate::theme::on_fill(theme.accent)
                            } else {
                                theme.text_dim
                            }),
                    )
                    .fill(if can_save {
                        theme.accent
                    } else {
                        theme.bg_pill
                    })
                    .corner_radius(CornerRadius::same(theme.radius_md))
                    .min_size(Vec2::new(96.0, 30.0));
                    let primary = ui.add_enabled(can_save, primary).on_disabled_hover_text(
                        validation
                            .clone()
                            .unwrap_or_else(|| tr!("Give the playlist a name")),
                    );
                    if primary.clicked() {
                        actions.save = Some(state.draft.clone());
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(tr!(Msg::S2CEB11BE2290BB1B))
                                    .font(crate::theme::font(12.0))
                                    .color(theme.text_secondary),
                            )
                            .fill(theme.bg_pill)
                            .stroke(Stroke::new(1.0, theme.border_subtle))
                            .corner_radius(CornerRadius::same(theme.radius_md))
                            .min_size(Vec2::new(84.0, 30.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        });

    if closed || cancel {
        is_open = false;
    }
    state.is_open = is_open;
    actions
}

/// One rule: field, operator, value, and a remove control on a single card.
mod rules;
mod widgets;

use rules::{add_rule_button, render_rule_row};
use widgets::{card, labelled_row, render_match_summary, section_heading, theme_form_widgets};
