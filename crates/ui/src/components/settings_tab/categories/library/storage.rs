//! Music library storage and scan directories.

use crate::components::settings_tab::widgets::{
    badge_label, card_header, pill_btn, setting_card, setting_item,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self, Sense, Vec2};
use std::path::PathBuf;

pub(super) fn render_storage_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_folder,
            tr!("Music Library Storage & Directories"),
            tr!("Manage monitored folders and scan for new audio files, albums, and embedded artwork"),
            Some((
                if extra.is_scanning {
                    "SCANNING..."
                } else {
                    "READY"
                },
                if extra.is_scanning {
                    theme.accent_highlight.linear_multiply(0.4)
                } else {
                    theme.bg_pill
                },
                if extra.is_scanning {
                    crate::theme::on_fill(theme.accent_highlight)
                } else {
                    theme.text_secondary
                },
            )),
            theme,
        );

        setting_item(
            ui,
            tr!("Cataloged Tracks"),
            tr!("Indexed audio files in local SQLite library database"),
            theme,
            |ui| {
                badge_label(
                    ui,
                    format!(
                        "{} indexed",
                        crate::components::count_label(extra.track_count, "track", "tracks")
                    ),
                    theme,
                );
            },
        );

        setting_item(
            ui,
            tr!("Import Music"),
            tr!("Use the system file picker to add songs or whole folders to the library"),
            theme,
            |ui| {
                ui.add_enabled_ui(!extra.import_active, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);

                        if ui
                            .add(pill_btn(tr!(Msg::S3D973E682A0E8DCA), true, theme))
                            .clicked()
                        {
                            actions.import_files = true;
                        }
                        if ui
                            .add(pill_btn(tr!(Msg::SA26A7865D8B6F054), false, theme))
                            .clicked()
                        {
                            actions.import_folder = true;
                        }
                        if ui
                            .add(pill_btn(tr!(Msg::S927FD885EC2CFC42), false, theme))
                            .clicked()
                        {
                            actions.import_playlist = true;
                        }
                        if extra.import_active {
                            ui.label(
                                egui::RichText::new(tr!("waiting for file picker…"))
                                    .font(crate::theme::font(11.5))
                                    .color(theme.text_muted),
                            );
                        }
                    });
                });
            },
        );

        setting_item(
            ui,
            tr!("Find Duplicate Tracks"),
            tr!("Group tracks with identical audio content (matched by fingerprint, not tags) and remove the extra copies"),
            theme,
            |ui| {
                ui.horizontal(|ui| {
                    if ui.add(pill_btn(tr!(Msg::SCD03664EB9D51130), false, theme)).clicked() {
                        actions.find_duplicates = true;
                    }
                    if ui.add(pill_btn(&tr!("Fetch Missing Artwork…"), false, theme)).clicked() {
                        actions.open_artwork_fetch = true;
                    }
                });
            },
        );

        setting_item(
            ui,
            tr!("Add a stream URL"),
            tr!("Play an internet radio or stream URL directly, without importing a file."),
            theme,
            |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.stream_url_draft)
                            .hint_text("https://radio.example.com/stream")
                            .desired_width(220.0)
                            .font(crate::theme::font(12.0)),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.stream_name_draft)
                            .hint_text(tr!("Stream name (optional)"))
                            .desired_width(140.0)
                            .font(crate::theme::font(12.0)),
                    );
                    if ui.add(pill_btn(tr!("Add stream"), false, theme)).clicked() {
                        let url = state.stream_url_draft.trim().to_string();
                        if !url.is_empty() {
                            actions.add_stream_url = Some((state.stream_name_draft.clone(), url));
                            state.stream_url_draft.clear();
                            state.stream_name_draft.clear();
                        }
                    }
                });
            },
        );

        setting_item(
            ui,
            tr!("Or Type a Directory"),
            tr!("Advanced: index a folder by typing its absolute path"),
            theme,
            |ui| {
                let edit = egui::TextEdit::singleline(&mut state.new_scan_path)
                    .hint_text(tr!("/home/user/Music..."))
                    .desired_width(200.0)
                    .font(crate::theme::font(12.0));
                ui.add(edit);
                if ui
                    .add(pill_btn(tr!(Msg::S58F5A4DBDD4BD584), false, theme))
                    .clicked()
                    && !state.new_scan_path.is_empty()
                {
                    let path = PathBuf::from(state.new_scan_path.trim());
                    if path.exists() {
                        actions.trigger_scan = Some(path);
                        state.new_scan_path.clear();
                    }
                }
            },
        );

        if !extra.imported_dirs.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr!("Imported File Locations:"))
                    .font(crate::theme::font(12.0))
                    .strong()
                    .color(theme.text_secondary),
            );
            for dir in extra.imported_dirs {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);
                    let (folder_rect, _) =
                        ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
                    crate::components::icons::draw_folder(ui, folder_rect, theme.accent_warm);
                    ui.label(
                        egui::RichText::new(dir.to_string_lossy())
                            .font(crate::theme::font(12.0))
                            .color(theme.text_primary),
                    );
                });
            }
        }

        if !extra.scan_roots.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr!("Monitored Music Folders:"))
                    .font(crate::theme::font(12.0))
                    .strong()
                    .color(theme.text_secondary),
            );

            for root in extra.scan_roots {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);
                    let (folder_rect, _) =
                        ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
                    crate::components::icons::draw_folder(ui, folder_rect, theme.accent);
                    ui.label(
                        egui::RichText::new(root.path.to_string_lossy())
                            .font(crate::theme::font(12.0))
                            .color(theme.text_primary),
                    );

                    let path_clone = root.path.clone();
                    let id_clone = root.id;
                    if ui
                        .add(pill_btn(tr!(Msg::S0095E23ABF1B93A9), false, theme))
                        .clicked()
                    {
                        actions.trigger_scan = Some(path_clone);
                    }
                    if ui
                        .add(pill_btn(tr!(Msg::SEA4F08110BB8F15D), false, theme))
                        .clicked()
                    {
                        actions.remove_scan_root = Some(id_clone);
                    }
                });
            }
        }
    });

    // Library backup & restore: one portable file for the whole library
    // (tracks, playlists, ratings, history, settings), staged restores
    // applied at the next launch with the current database kept aside.
}
