//! The Library & App category: storage, scan roots, imports, duplicates,
//! language, smart playlists, instances, and file organisation.

use super::super::widgets::{
    badge_label, card_header, language_label, pill_btn, setting_card, setting_item,
    setting_item_toggle, toggle_switch,
};
use super::super::{SettingsCategory, SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Sense, Vec2};
use std::path::PathBuf;

pub(in crate::components::settings_tab) fn render_library_category(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    // Card 1: Interface & Language
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            &tr!("Interface & Language"),
            &tr!("The language the interface speaks; the system locale decides when unset"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Language"),
            &tr!("Follow the system locale, or choose a language explicitly"),
            theme,
            |ui| {
                let current = extra.locale;
                egui::ComboBox::from_id_salt("settings_language")
                    .selected_text(language_label(current))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current.is_empty(), tr!("Auto (system)"))
                            .clicked()
                        {
                            actions.locale_changed = Some(String::new());
                        }
                        for locale in crate::i18n::Locale::ALL {
                            let code = locale.code();
                            let label = format!(
                                "{} · {}%",
                                locale.native_name(),
                                crate::i18n::coverage(locale).percent()
                            );
                            if ui.selectable_label(current == code, label).clicked() {
                                actions.locale_changed = Some(code.to_string());
                            }
                        }
                    });
            },
        );

        let active_coverage = crate::i18n::coverage(crate::i18n::locale());
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(tr_args!(
                "This interface is {percent}% translated; untranslated text falls back to English.",
                "percent" => active_coverage.percent()
            ))
            .small()
            .color(theme.text_muted),
        );

        if setting_item_toggle(
            ui,
            &tr!("Reduce Motion"),
            &tr!("Disable hover and transition animations across the interface"),
            theme,
            &mut state.reduce_motion,
        ) {
            actions.reduce_motion_changed = Some(state.reduce_motion);
        }
    });

    // Card 2: Smart Playlists
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_list_icon,
            &tr!("Smart Playlists"),
            &tr!("When the saved queries over your library are run again"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Smart Playlist Refresh"),
            &tr!("Re-evaluate the saved queries after every scan, on a timer, or only on request"),
            theme,
            |ui| {
                let policy = state.smart_refresh.policy;
                egui::ComboBox::from_id_salt("settings_smart_refresh")
                    .selected_text(policy.label())
                    .show_ui(ui, |ui| {
                        for option in domain::smart::SmartRefreshPolicy::ALL {
                            if ui
                                .selectable_label(policy == option, option.label())
                                .on_hover_text(option.description())
                                .clicked()
                            {
                                state.smart_refresh.policy = option;
                            }
                        }
                    });
            },
        );

        setting_item(
            ui,
            &tr!("Refresh Interval"),
            &tr!("How many minutes pass between two refreshes under the timer policy"),
            theme,
            |ui| {
                let mut minutes = state.smart_refresh.interval_minutes as f32;
                let enabled =
                    state.smart_refresh.policy == domain::smart::SmartRefreshPolicy::Interval;
                let response = ui.add_enabled(
                    enabled,
                    egui::Slider::new(&mut minutes, 1.0..=120.0)
                        .suffix(" min")
                        .step_by(1.0),
                );
                if enabled && response.changed() {
                    state.smart_refresh.interval_minutes = minutes.round() as u32;
                }
            },
        );
    });

    // Card 3: Recommendation Engine
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_trending_up,
            &tr!("Recommendation Engine"),
            &tr!("A private, on-device mix that learns from what you play, skip, like and rate"),
            Some((
                if state.recommendation_enabled {
                    "ON"
                } else {
                    "OFF"
                },
                theme.bg_pill,
                theme.accent,
            )),
            theme,
        );

        if setting_item_toggle(
            ui,
            &tr!("Enable For You"),
            &tr!("Show the For You chip beside Lossless and Hi-Res, and learn from playback. Everything stays on this device."),
            theme,
            &mut state.recommendation_enabled,
        ) {
            actions.recommendation_enabled_changed = Some(state.recommendation_enabled);
        }

        setting_item(
            ui,
            &tr!("Batch Size"),
            &tr!("How many new tracks each refill adds after playback and feedback"),
            theme,
            |ui| {
                let mut batch = state.recommendation_batch_size as u32;
                if ui
                    .add(egui::Slider::new(&mut batch, 4..=30).suffix(tr!(" tracks")))
                    .changed()
                {
                    state.recommendation_batch_size = batch as usize;
                    actions.recommendation_batch_size_changed = Some(batch as usize);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Analysis Quality"),
            &tr!("How much of each file the background analyser samples"),
            theme,
            |ui| {
                let current = state.recommendation_analysis_quality;
                egui::ComboBox::from_id_salt("settings_recommendation_quality")
                    .selected_text(analysis_quality_label(current))
                    .show_ui(ui, |ui| {
                        for option in crate::state::AnalysisQuality::ALL {
                            if ui
                                .selectable_label(current == option, analysis_quality_label(option))
                                .on_hover_text(analysis_quality_description(option))
                                .clicked()
                            {
                                state.recommendation_analysis_quality = option;
                                actions.recommendation_analysis_quality_changed = Some(option);
                            }
                        }
                    });
            },
        );

        setting_item(
            ui,
            &tr!("Library Analysis"),
            &tr!("Decode every track missing audio features in the background; playback keeps running"),
            theme,
            |ui| {
                if extra.recommendation.analysis_running {
                    if ui
                        .add(pill_btn(tr!("Cancel"), false, theme))
                        .clicked()
                    {
                        actions.cancel_recommendation_analysis = true;
                    }
                } else {
                    let response = ui.add_enabled(
                        state.recommendation_enabled,
                        pill_btn(tr!("Analyze all"), false, theme),
                    );
                    let response = response.on_disabled_hover_text(tr!(
                        "Enable For You to analyze the library"
                    ));
                    if response.clicked() {
                        actions.start_recommendation_analysis = true;
                    }
                }
            },
        );

        let rec = &extra.recommendation;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_sm, 0.0);
            let label = if rec.analysis_running {
                tr_args!(
                    "{done} of {total} analyzed · {failed} failed",
                    "done" => rec.analysis_done,
                    "total" => rec.analysis_total,
                    "failed" => rec.analysis_failed
                )
            } else {
                tr_args!(
                    "{analyzed} of {total} tracks analyzed · {feedback} feedback events",
                    "analyzed" => rec.analyzed,
                    "total" => rec.total,
                    "feedback" => rec.feedback
                )
            };
            ui.label(
                egui::RichText::new(label)
                    .font(crate::theme::font(11.5))
                    .color(theme.text_muted),
            );
        });
        if rec.analysis_running && !rec.analysis_current.is_empty() {
            ui.label(
                egui::RichText::new(rec.analysis_current)
                    .font(crate::theme::font(11.0))
                    .color(theme.text_secondary),
            );
        }

        setting_item(
            ui,
            &tr!("Clear Listening History"),
            &tr!("Delete the stored likes, skips and ratings that tune the feed. The audio features stay cached."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Clear history"), false, theme))
                    .clicked()
                {
                    actions.clear_recommendation_history = true;
                }
            },
        );
    });

    // Card 4: Theme & Visual Aesthetics
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_moon,
            &tr!("Theme & Visual Aesthetics"),
            &tr!("Obsidian surfaces, jade highlights, and typography for the player shell"),
            Some((
                if extra.is_dark_theme {
                    "OBSIDIAN"
                } else {
                    "LIGHT MODE"
                },
                theme.bg_pill,
                theme.accent,
            )),
            theme,
        );

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(tr!("Open Themes & Appearance →"))
                            .font(crate::theme::font(12.0))
                            .strong()
                            .color(crate::theme::on_fill(theme.accent)),
                    )
                    .fill(theme.accent)
                    .corner_radius(CornerRadius::same(theme.radius_md))
                    .min_size(Vec2::new(180.0, 30.0)),
                )
                .clicked()
            {
                state.active_category = SettingsCategory::Appearance;
            }

            let lbl = if extra.is_dark_theme {
                "Switch to Light Mode"
            } else {
                "Switch to Dark Mode"
            };
            if ui
                .button(
                    egui::RichText::new(lbl)
                        .font(crate::theme::font(12.0))
                        .color(theme.accent_highlight),
                )
                .clicked()
            {
                actions.toggle_theme = true;
            }
        });
    });

    // Card 4: Music Library & Monitored Directories
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_folder,
            &tr!("Music Library Storage & Directories"),
            &tr!("Manage monitored folders and scan for new audio files, albums, and embedded artwork"),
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
            &tr!("Cataloged Tracks"),
            &tr!("Indexed audio files in local SQLite library database"),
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
            &tr!("Import Music"),
            &tr!("Use the system file picker to add songs or whole folders to the library"),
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
            &tr!("Find Duplicate Tracks"),
            &tr!("Group tracks with identical audio content (matched by fingerprint, not tags) and remove the extra copies"),
            theme,
            |ui| {
                ui.horizontal(|ui| {
                    if ui.add(pill_btn(tr!(Msg::SCD03664EB9D51130), false, theme)).clicked() {
                        actions.find_duplicates = true;
                    }
                    if ui.add(pill_btn("Fetch Missing Artwork…", false, theme)).clicked() {
                        actions.open_artwork_fetch = true;
                    }
                });
            },
        );

        setting_item(
            ui,
            &tr!("Add a stream URL"),
            &tr!("Play an internet radio or stream URL directly, without importing a file."),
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
            &tr!("Or Type a Directory"),
            &tr!("Advanced: index a folder by typing its absolute path"),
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
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            &tr!("Library backup"),
            &tr!("One portable file holding the whole library, and a restore that takes effect on the next launch"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Back up library"),
            &tr!("Copy tracks, playlists, ratings, history and settings into one portable file."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Back up library"), false, theme))
                    .clicked()
                {
                    actions.backup_library = true;
                }
            },
        );

        setting_item(
            ui,
            &tr!("Restore library"),
            &tr!("Restart to apply a backup; the current library is kept as a pre-restore copy."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Restore library"), false, theme))
                    .clicked()
                {
                    actions.restore_library = true;
                }
            },
        );
    });

    // Card 5: Organize Files
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_list_icon,
            &tr!("Organize Files"),
            &tr!("Rename and re-sort files on disk to a naming scheme, with a full preview before anything moves"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Batch Rename & Sort"),
            &tr!("Build names from tags — e.g. {artist}/{album}/{track} - {title}. Existing files are never overwritten."),
            theme,
            |ui| {
                if ui.add(pill_btn(tr!(Msg::S8E7A2EB1BB92D5DF), false, theme)).clicked() {
                    state.request_organize = true;
                }
            },
        );
    });

    // Card 6: Application Instances
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_puzzle,
            &tr!("Application Instances"),
            &tr!("How a second launch behaves while this window is open"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Allow multiple instances"),
            &tr!("Off (default): a second launch brings this window forward and exits. On: it opens another window; the SQLite library is WAL-mode, so concurrent windows are safe. Takes effect next launch."),
            theme,
            |ui| {
                toggle_switch(ui, &mut state.allow_multiple_instances, theme);
            },
        );
    });

    // Card 7: About ShadowPlayer
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            &tr!("About ShadowPlayer"),
            &tr!("Audiophile Local Desktop Music Player"),
            Some((
                concat!("v", env!("CARGO_PKG_VERSION")),
                theme.bg_pill,
                theme.accent,
            )),
            theme,
        );

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_3xl, 0.0);
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 48.0), Sense::hover());
            ui.painter_at(logo_rect).rect_filled(
                logo_rect,
                CornerRadius::same(theme.radius_lg),
                theme.bg_pill,
            );
            crate::components::icons::draw_logo(
                ui,
                logo_rect.shrink2(Vec2::splat(6.0)),
                theme.accent_warm,
            );

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);
                ui.label(
                    egui::RichText::new(tr!("ShadowPlayer"))
                        .font(crate::theme::font(15.0))
                        .strong()
                        .color(theme.text_primary),
                );
                ui.label(
                    egui::RichText::new(tr!(
                        "Music for a better you - Audiophile Local Desktop Music Player"
                    ))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_secondary),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Engine: {} v{} | Framework: egui v0.37.0 / eframe | SQLite FTS5",
                        audio_session::engine::NAME,
                        audio_session::engine::VERSION
                    ))
                    .font(crate::theme::font(11.0))
                    .color(theme.text_muted),
                );
            });
        });
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Category 7: Themes & Appearance
// ─────────────────────────────────────────────────────────────────────────────

/// Localised labels for the analysis quality presets.
///
/// The state enum stays free of presentation strings; the settings card is the
/// only place that names them.
fn analysis_quality_label(quality: crate::state::AnalysisQuality) -> String {
    match quality {
        crate::state::AnalysisQuality::LowResource => tr!("Low resource"),
        crate::state::AnalysisQuality::Balanced => tr!("Balanced"),
        crate::state::AnalysisQuality::HighQuality => tr!("High quality"),
    }
}

fn analysis_quality_description(quality: crate::state::AnalysisQuality) -> String {
    match quality {
        crate::state::AnalysisQuality::LowResource => {
            tr!("Fastest indexing; best for very large libraries or low-power machines")
        }
        crate::state::AnalysisQuality::Balanced => {
            tr!("Recommended: a good balance between indexing time and stable features")
        }
        crate::state::AnalysisQuality::HighQuality => {
            tr!("Samples more audio with a larger FFT; slowest, most detailed")
        }
    }
}
