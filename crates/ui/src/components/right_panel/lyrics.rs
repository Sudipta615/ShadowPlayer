//! The Lyrics tab of the right panel.
use eframe::egui::{self, Vec2};

use super::{RightPanel, RightPanelAction};
use crate::services::{lyrics_service::Request, LyricsSource};

impl<'a> RightPanel<'a> {
    pub(super) fn render_lyrics_tab(&mut self, ui: &mut egui::Ui, action: &mut RightPanelAction) {
        // Lyrics Tab Content. A missing source means the lookup
        // has not finished yet: tag lyrics are read off-thread,
        // sidecars and tag reads share the same worker.
        let lyrics_resolved = self.lyrics_source.is_some();
        let track_id = self.current_track.map(|t| t.id);

        // A draft belongs to exactly one track: never let it
        // be saved onto the next song.
        if self.lyrics_editor.track_id.is_some() && self.lyrics_editor.track_id != track_id {
            self.lyrics_editor.close();
        }
        let editing_here = self.lyrics_editor.editing && self.lyrics_editor.track_id == track_id;

        if let Some(id) = track_id {
            ui.add_enabled_ui(!self.lyrics_busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    if editing_here {
                        if ui.small_button(tr!("Save")).clicked() {
                            action.lyrics_request =
                                Some(Request::Save(self.lyrics_editor.draft.clone()));
                        }
                        if ui.small_button(tr!("Cancel")).clicked() {
                            self.lyrics_editor.close();
                        }
                    } else {
                        if ui
                            .small_button(tr!("Choose file…"))
                            .on_hover_text(tr!("Choose a .lrc or .txt file for this track."))
                            .clicked()
                        {
                            action.lyrics_request = Some(Request::Choose);
                        }
                        let reset = self.lyrics_source == Some(LyricsSource::Manual);
                        if ui
                            .small_button(if reset {
                                tr!("Use auto")
                            } else {
                                tr!("Reload")
                            })
                            .on_hover_text(tr!("Check nearby files and embedded lyrics again."))
                            .clicked()
                        {
                            action.lyrics_request = Some(Request::Automatic);
                        }
                        if ui.small_button(tr!("Edit")).clicked() {
                            self.lyrics_editor
                                .begin(id, self.plain_lyrics.unwrap_or("").to_string());
                        }
                    }
                });
            });
            if !editing_here {
                let caption = match self.lyrics_source {
                    Some(LyricsSource::Manual) if self.lyrics_lines.is_empty() => {
                        Some(tr!("Selected file · Plain text"))
                    }
                    Some(LyricsSource::Manual) => Some(tr!("Selected file · Synced")),
                    Some(LyricsSource::Tag) => Some(tr!("Synced · embedded tags")),
                    Some(LyricsSource::Sidecar) => Some(tr!("Synced · LRC sidecar")),
                    Some(LyricsSource::PlainText) => Some(tr!("Unsynced lyrics — no timestamps")),
                    _ => None,
                };
                if let Some(caption) = caption {
                    ui.label(
                        egui::RichText::new(caption)
                            .font(crate::theme::font(11.0))
                            .color(self.theme.text_dim),
                    );
                }
            }
        }
        ui.add_space(6.0);

        if editing_here {
            ui.label(
            egui::RichText::new(tr!(
                "Edit the raw lyrics. Timestamps such as [00:12.50] stay synced; save writes a .lrc file beside the track."
            ))
            .font(crate::theme::font(11.0))
            .color(self.theme.text_dim),
        );
            ui.add_space(4.0);
            let editor_max_h = (ui.available_height() - 40.0).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt("lyrics_editor_scroll")
                .max_height(editor_max_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.lyrics_editor.draft)
                            .interactive(!self.lyrics_busy)
                            .desired_rows(16)
                            .desired_width(f32::INFINITY)
                            .hint_text(tr!("[00:00.00] First line\n[00:04.20] Second line"))
                            .font(egui::TextStyle::Monospace),
                    );
                });
            if let Some(error) = &self.lyrics_editor.error {
                ui.label(
                    egui::RichText::new(error)
                        .font(crate::theme::font(11.0))
                        .color(self.theme.destructive),
                );
            }
        } else if self.lyrics_lines.is_empty() {
            if let Some(plain) = self.plain_lyrics {
                egui::ScrollArea::vertical()
                    .id_salt((
                        "plain_lyrics_scroll",
                        track_id,
                        self.lyrics_source.map(|s| s as u8),
                    ))
                    .max_height((ui.available_height() - self.theme.space_sm).max(120.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, self.theme.space_sm);
                        let clip = ui.clip_rect();
                        let width = ui.available_width();
                        for line in plain.lines() {
                            let est_h =
                                crate::components::text::estimated_line_height(line, 13.0, width);
                            let top = ui.cursor().min.y;
                            if top + est_h < clip.top() - 240.0 || top > clip.bottom() + 240.0 {
                                ui.add_space(est_h);
                                continue;
                            }
                            ui.label(
                                egui::RichText::new(line)
                                    .font(crate::theme::font(13.0))
                                    .color(self.theme.text_secondary),
                            );
                        }
                    });
            } else if track_id.is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(tr!("No track playing yet."))
                            .font(crate::theme::font(13.5))
                            .color(self.theme.text_muted),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(tr!("Play a track to see its lyrics here."))
                            .font(crate::theme::font(11.5))
                            .color(self.theme.text_dim),
                    );
                });
            } else if !lyrics_resolved {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(tr!("Looking for lyrics..."))
                            .font(crate::theme::font(13.5))
                            .color(self.theme.text_muted),
                    );
                });
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(tr!("No lyrics available"))
                            .font(crate::theme::font(13.5))
                            .color(self.theme.text_muted),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(tr!("Place a .lrc or .txt file beside the track,"))
                            .font(crate::theme::font(11.5))
                            .color(self.theme.text_dim),
                    );
                    ui.label(
                        egui::RichText::new(tr!("or embed lyrics in the file's tags."))
                            .font(crate::theme::font(11.5))
                            .color(self.theme.text_dim),
                    );
                });
            }
        } else {
            let active_idx = self.active_lyric_idx;

            // Sync offset: nudge every timestamp when this file's lyrics
            // run ahead of or behind the audio. Applies to the highlight
            // above and to click-to-seek targets below.
            let offset = self.lyrics_editor.offset_secs;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(tr!("Lyrics sync offset"))
                        .font(crate::theme::font(11.0))
                        .color(self.theme.text_dim),
                );
                ui.label(
                    egui::RichText::new(format!("{offset:+.1}s"))
                        .font(crate::theme::font(11.0))
                        .color(self.theme.text_muted),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                if ui.small_button("−0.5s").clicked() {
                    self.lyrics_editor.offset_secs = (offset - 0.5).clamp(-10.0, 10.0);
                }
                if ui.small_button("+0.5s").clicked() {
                    self.lyrics_editor.offset_secs = (offset + 0.5).clamp(-10.0, 10.0);
                }
                if offset != 0.0 && ui.small_button(tr!("Reset")).clicked() {
                    self.lyrics_editor.offset_secs = 0.0;
                }
            });
            ui.add_space(4.0);

            let scroll_h = (ui.available_height() - self.theme.space_sm).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt(("lyrics_scroll_area", track_id))
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, self.theme.space_lg);

                    // Windowed rendering: laying out every line every
                    // frame costs real CPU on long songs. Lines far
                    // outside the clip rect become height-estimated
                    // spacers; the cursor read each iteration keeps the
                    // estimate honest as real labels report true heights.
                    let clip = ui.clip_rect();
                    let width = ui.available_width();
                    for (idx, line) in self.lyrics_lines.iter().enumerate() {
                        let is_current = Some(idx) == active_idx;
                        let follow = follow_line(active_idx, idx);

                        let (font_size, color) = if is_current {
                            (16.0, self.theme.accent_highlight)
                        } else if active_idx.is_some_and(|active| idx < active) {
                            (12.5, self.theme.text_muted)
                        } else {
                            (13.0, self.theme.text_secondary)
                        };

                        let est_h = crate::components::text::estimated_line_height(
                            &line.text, font_size, width,
                        );
                        let top = ui.cursor().min.y;
                        if !follow
                            && (top + est_h < clip.top() - 240.0 || top > clip.bottom() + 240.0)
                        {
                            ui.add_space(est_h);
                            continue;
                        }

                        let rich = if is_current {
                            egui::RichText::new(&line.text)
                                .font(crate::theme::font(font_size))
                                .strong()
                                .color(color)
                        } else {
                            egui::RichText::new(&line.text)
                                .font(crate::theme::font(font_size))
                                .color(color)
                        };

                        // Clicking a line seeks to it (plus the sync
                        // offset), like every other synced-lyrics view.
                        let label_resp = ui.add(egui::Label::new(rich).sense(egui::Sense::click()));
                        let label_resp = label_resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tr!("Seek to this line"));
                        label_resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                tr!("Seek to this line"),
                            )
                        });
                        if label_resp.clicked() {
                            action.seek_to = Some((line.start_time_secs + offset).max(0.0));
                        }
                        if follow {
                            label_resp.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
        }
    }
}

// Keep the scroll target rendered even outside the virtualized window.
// During the intro the first line is visible but not yet highlighted.
fn follow_line(active: Option<usize>, index: usize) -> bool {
    active.unwrap_or(0) == index
}

#[cfg(test)]
mod tests {
    use super::follow_line;

    #[test]
    fn seeking_back_into_intro_follows_first_line() {
        for active in [Some(23), None, Some(0), Some(1)] {
            let targets: Vec<_> = (0..36).filter(|&i| follow_line(active, i)).collect();
            assert_eq!(targets, [active.unwrap_or_default()]);
        }
    }
}
