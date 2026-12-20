//! Waveform visualiser and the elapsed/bar/total scrubber row.

use super::{NowPlayingCard, NowPlayingEvents};
use crate::components::visualizer::VisualizerWidget;
use eframe::egui::{self, Sense, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_progress(
        &self,
        ui: &mut Ui,
        events: &mut NowPlayingEvents,
        compact: bool,
        dense: bool,
    ) {
        // 3. Show the decorative waveform until cached peaks are available.
        // The compact
        // layout needs the vertical space for the table, so it is
        // omitted below the responsive breakpoint.
        let time_label_w = if self.duration_secs >= 3600.0 {
            58.0
        } else {
            38.0
        };
        let time_gap = 8.0;
        let bar_width = (ui.available_width() - (time_label_w * 2.0 + time_gap * 2.0)).max(60.0);
        if !compact {
            let progress = if self.duration_secs > 0.0 {
                (self.position_secs / self.duration_secs) as f32
            } else {
                0.0
            };
            ui.horizontal(|ui| {
                ui.add_space(time_label_w + time_gap);
                ui.add_enabled_ui(
                    self.format_str.is_some() && self.duration_secs > 0.0,
                    |ui| {
                        let (_vis_resp, vis_seek) =
                            VisualizerWidget::new(self.is_playing, self.theme)
                                .peaks(self.waveform)
                                .progress(progress)
                                .show(ui, Vec2::new(bar_width, 42.0));
                        if let Some(norm) = vis_seek {
                            events.seek_secs = Some(norm as f64 * self.duration_secs);
                        }
                    },
                );
            });

            ui.add_space(3.0);
        }

        if self.format_str.is_none() {
            return;
        }
        // 4. Progress Scrubber Row (Elapsed - Bar - Total)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(time_gap, 0.0);

            let elapsed_str = crate::components::text::format_duration(self.position_secs);
            let duration_str = crate::components::text::format_duration(self.duration_secs);

            let (lbl1, _) = ui.allocate_exact_size(
                Vec2::new(time_label_w, if dense { 12.0 } else { 16.0 }),
                Sense::hover(),
            );
            ui.painter_at(lbl1).text(
                lbl1.center(),
                egui::Align2::CENTER_CENTER,
                &elapsed_str,
                crate::theme::font(12.0),
                self.theme.text_secondary,
            );

            // Waveform scrubber. Falls back to the plain line
            // while the first decode is still running.
            let (_bar_resp, seek) = crate::components::waveform_seek::WaveformSeek {
                peaks: None,
                position_secs: self.position_secs,
                duration_secs: self.duration_secs,
                height: if dense { 12.0 } else { 16.0 },
                width: Some(bar_width),
                theme: self.theme,
            }
            .show(ui);
            if let Some(norm) = seek {
                events.seek_secs = Some(norm as f64 * self.duration_secs);
            }

            let (lbl2, _) = ui.allocate_exact_size(
                Vec2::new(time_label_w, if dense { 12.0 } else { 16.0 }),
                Sense::hover(),
            );
            ui.painter_at(lbl2).text(
                lbl2.center(),
                egui::Align2::CENTER_CENTER,
                &duration_str,
                crate::theme::font(12.0),
                self.theme.text_secondary,
            );
        });

        ui.add_space(4.0);
    }
}
