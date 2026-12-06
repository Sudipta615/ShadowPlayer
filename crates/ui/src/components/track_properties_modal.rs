use crate::components::text::format_duration;
use crate::theme::Theme;
use domain::models::Track;
use eframe::egui::{self, CornerRadius, Stroke, Vec2};

pub fn show_track_properties_modal(
    ctx: &egui::Context,
    track: Option<&Track>,
    is_open: &mut bool,
    theme: &Theme,
) {
    let Some(track) = track else {
        return;
    };
    if !*is_open {
        return;
    }

    let closed = crate::dialog::show_modal_scrollable(
        ctx,
        "track_properties",
        "Track Properties & Audio Details",
        460.0,
        theme,
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_md);

            let card_frame = egui::Frame::NONE
                .fill(theme.bg_card)
                .stroke(Stroke::new(1.0_f32, theme.border_card))
                .corner_radius(CornerRadius::same(theme.radius_md))
                .inner_margin(egui::Margin::symmetric(
                    theme.space_lg as i8,
                    theme.space_md as i8,
                ));

            card_frame.show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 6.0);

                    render_property_row(ui, "Title", &track.title, theme);
                    render_property_row(ui, "Artist", &track.artist, theme);
                    render_property_row(
                        ui,
                        "Album",
                        if track.album.is_empty() {
                            "—"
                        } else {
                            &track.album
                        },
                        theme,
                    );
                    render_property_row(ui, "Genre", track.genre.as_deref().unwrap_or("—"), theme);
                    render_property_row(
                        ui,
                        "Year",
                        &track
                            .year
                            .map(|y| y.to_string())
                            .unwrap_or_else(|| "—".into()),
                        theme,
                    );
                    render_property_row(
                        ui,
                        "Track / Disc",
                        &format!(
                            "{}/{}",
                            track.track_number.unwrap_or(0),
                            track.disc_number.unwrap_or(1)
                        ),
                        theme,
                    );
                    render_property_row(
                        ui,
                        "Duration",
                        &format_duration(track.duration_secs as f64),
                        theme,
                    );

                    ui.separator();

                    render_property_row(
                        ui,
                        "Format",
                        &format!(
                            "{} ({})",
                            track.format,
                            if track.is_lossless {
                                "Lossless"
                            } else {
                                "Lossy"
                            }
                        ),
                        theme,
                    );
                    render_property_row(
                        ui,
                        "Sample Rate",
                        &if track.sample_rate == 0 {
                            "unknown".to_string()
                        } else {
                            format!("{} Hz", track.sample_rate)
                        },
                        theme,
                    );
                    render_property_row(
                        ui,
                        "Channels",
                        &if track.channels == 0 {
                            "unknown".to_string()
                        } else {
                            format!(
                                "{} ({})",
                                track.channels,
                                if track.channels == 2 {
                                    "Stereo"
                                } else {
                                    "Mono / Multi"
                                }
                            )
                        },
                        theme,
                    );
                    if let Some(br) = track.bitrate_kbps {
                        render_property_row(ui, "Bitrate", &format!("{} kbps", br), theme);
                    }
                    if let Some(lufs) = track.r128_loudness_lufs {
                        render_property_row(
                            ui,
                            "R128 Loudness",
                            &format!("{:.1} LUFS", lufs),
                            theme,
                        );
                    }
                    if let Some(db) = track.replaygain_track_db {
                        render_property_row(
                            ui,
                            "ReplayGain (track)",
                            &format!("{db:+.2} dB", db = db),
                            theme,
                        );
                    }
                    if let Some(db) = track.replaygain_album_db {
                        render_property_row(
                            ui,
                            "ReplayGain (album)",
                            &format!("{db:+.2} dB", db = db),
                            theme,
                        );
                    }
                    if track.replaygain_track_db.is_none() && track.replaygain_album_db.is_none() {
                        render_property_row(
                            ui,
                            "ReplayGain",
                            "Not measured — run a loudness scan from Settings",
                            theme,
                        );
                    }

                    let size_mb = track.file_size_bytes as f64 / (1024.0 * 1024.0);
                    render_property_row(
                        ui,
                        "File Size",
                        &format!("{:.2} MB ({} bytes)", size_mb, track.file_size_bytes),
                        theme,
                    );
                    render_property_row(
                        ui,
                        "Play Count",
                        &crate::components::count_label(
                            track.play_count as usize,
                            &tr!("time"),
                            &tr!("times"),
                        ),
                        theme,
                    );
                    render_rating_row(ui, track.rating, theme);
                    render_property_row(
                        ui,
                        "Lyrics",
                        if track.has_lyrics {
                            "Available"
                        } else {
                            "None"
                        },
                        theme,
                    );
                    if let Some(depth) = track.bit_depth {
                        render_property_row(ui, "Bit Depth", &format!("{depth} bit"), theme);
                    }

                    ui.separator();

                    ui.label(
                        egui::RichText::new(tr!("File Path:"))
                            .font(crate::theme::font(11.5))
                            .color(theme.text_muted),
                    );
                    ui.label(
                        egui::RichText::new(track.path.to_string_lossy())
                            .font(crate::theme::mono_font(11.0))
                            .color(theme.text_secondary),
                    );
                });
            });
        },
    );
    if closed {
        *is_open = false;
    }
}

fn render_rating_row(ui: &mut egui::Ui, rating: u8, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [110.0, 18.0],
            egui::Label::new(
                egui::RichText::new(tr!("Rating"))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
            ),
        );
        let (rect, _) = ui.allocate_exact_size(Vec2::new(72.0, 16.0), egui::Sense::hover());
        crate::components::songs_table::paint_rating_stars(
            ui.painter(),
            rect.center(),
            rect.width(),
            rating,
            None,
            theme,
        );
        ui.label(
            egui::RichText::new(if rating == 0 {
                "Unrated".to_string()
            } else {
                format!("{rating} of 5")
            })
            .font(crate::theme::font(12.0))
            .color(theme.text_secondary),
        );
    });
}

fn render_property_row(ui: &mut egui::Ui, label: &str, value: &str, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [110.0, 18.0],
            egui::Label::new(
                egui::RichText::new(label)
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
            ),
        );
        ui.label(
            egui::RichText::new(value)
                .font(crate::theme::font(12.5))
                .color(theme.text_primary),
        );
    });
}
