//! The playback-controls row: transport, utility cluster, and sleep timer.

use super::{control_feedback, NowPlayingCard, NowPlayingEvents, SleepTimerRequest};
use eframe::egui::{self, CornerRadius, Rect, Sense, Stroke, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_controls(
        &self,
        ui: &mut Ui,
        events: &mut NowPlayingEvents,
        art_size: Vec2,
        compact: bool,
        dense: bool,
    ) {
        // 5. Playback Controls Row: Spacious center group + right-aligned EQ
        let row_h = if dense {
            34.0
        } else if compact {
            42.0
        } else {
            48.0
        };
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let avail_w = ui.available_width();
                // Right-hand utility cluster: 4 buttons (EQ, Signal Path,
                // Zones, Sleep Timer), each 28 px wide with 6 px gap.
                let right_btn_w = 28.0;
                let right_btn_gap = 6.0;
                let right_group_w = (4.0 * right_btn_w) + (3.0 * right_btn_gap);
                let play_size = (art_size.x * 0.30).clamp(32.0, 44.0);
                let gap = if avail_w < 440.0 {
                    6.0
                } else if compact {
                    10.0
                } else {
                    16.0
                };
                let transport_content_w = 22.0 + 24.0 + play_size + 24.0 + 22.0 + (gap * 4.0);
                let transport_avail =
                    (avail_w - right_group_w - self.theme.space_md).max(transport_content_w);
                let left_pad = ((transport_avail - transport_content_w) / 2.0).max(0.0);
                ui.add_space(left_pad);
                ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);

                // Shuffle Button
                let (shuf_slot, shuf_resp) =
                    ui.allocate_exact_size(Vec2::new(22.0, row_h), Sense::click());
                let shuf_rect = Rect::from_center_size(shuf_slot.center(), Vec2::new(20.0, 20.0));
                let shuffle_color = if self.is_shuffle {
                    self.theme.accent_highlight
                } else {
                    self.theme.text_muted
                };
                crate::components::icons::draw_shuffle(ui, shuf_rect, shuffle_color);
                let _ = shuf_resp.clone().on_hover_text(if self.is_shuffle {
                    "Shuffle on — click to turn off"
                } else {
                    "Shuffle — click to turn on"
                });
                control_feedback(ui, &shuf_resp, shuf_rect.expand(2.0), self.theme);
                shuf_resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        self.is_shuffle,
                        tr!("Shuffle"),
                    )
                });
                if shuf_resp.clicked() {
                    events.toggle_shuffle = true;
                }

                // Previous Track Button
                let (prev_slot, prev_resp) =
                    ui.allocate_exact_size(Vec2::new(24.0, row_h), Sense::click());
                let prev_rect = Rect::from_center_size(prev_slot.center(), Vec2::new(22.0, 22.0));
                crate::components::icons::draw_skip_prev(ui, prev_rect, self.theme.text_primary);
                let _ = prev_resp.clone().on_hover_text(tr!(Msg::S9C2CFDED8ECFF47F));
                control_feedback(ui, &prev_resp, prev_rect.expand(2.0), self.theme);
                prev_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Previous track"))
                });
                if prev_resp.clicked() {
                    events.prev_track = true;
                }

                // Play/Pause: one shared control so every theme's
                // silhouette (circle, rounded, pill, square) is
                // honoured here as well as in the mini/full views.
                let play_resp = crate::components::play_button::play_button(
                    ui,
                    play_size,
                    self.is_playing,
                    self.theme,
                );
                let _ =
                    play_resp
                        .clone()
                        .on_hover_text(if self.is_playing { "Pause" } else { "Play" });
                if play_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                play_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        if self.is_playing { "Pause" } else { "Play" },
                    )
                });
                if play_resp.clicked() {
                    events.toggle_play = true;
                }

                // Next Track Button
                let (next_slot, next_resp) =
                    ui.allocate_exact_size(Vec2::new(24.0, row_h), Sense::click());
                let next_rect = Rect::from_center_size(next_slot.center(), Vec2::new(22.0, 22.0));
                crate::components::icons::draw_skip_next(ui, next_rect, self.theme.text_primary);
                let _ = next_resp.clone().on_hover_text(tr!(Msg::SDC4932D8AABB325F));
                control_feedback(ui, &next_resp, next_rect.expand(2.0), self.theme);
                next_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Next track"))
                });
                if next_resp.clicked() {
                    events.next_track = true;
                }

                // Repeat Button
                let (rep_slot, rep_resp) =
                    ui.allocate_exact_size(Vec2::new(22.0, row_h), Sense::click());
                let rep_rect = Rect::from_center_size(rep_slot.center(), Vec2::new(20.0, 20.0));
                let repeat_color = if self.is_repeat {
                    self.theme.accent_highlight
                } else {
                    self.theme.text_muted
                };
                crate::components::icons::draw_repeat(ui, rep_rect, repeat_color);
                let _ = rep_resp.clone().on_hover_text(if self.is_repeat {
                    "Repeat on — click to change mode"
                } else {
                    "Repeat — click to repeat all"
                });
                control_feedback(ui, &rep_resp, rep_rect.expand(2.0), self.theme);
                rep_resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        self.is_repeat,
                        tr!("Repeat"),
                    )
                });
                if rep_resp.clicked() {
                    events.toggle_repeat = true;
                }

                // Utility Buttons (EQ, Audio Path, Zones, Timer) - RIGHT ALIGNED
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(right_btn_gap, 0.0);

                    // 1. EQ Panel Button
                    let (eq_slot, eq_resp) =
                        ui.allocate_exact_size(Vec2::new(right_btn_w, row_h), Sense::click());
                    let eq_rect = Rect::from_center_size(eq_slot.center(), Vec2::new(26.0, 26.0));
                    let ep = ui.painter_at(eq_rect);
                    let is_active = self.is_eq_open;
                    let bg = if is_active {
                        self.theme.accent_highlight.linear_multiply(0.25)
                    } else if eq_resp.hovered() {
                        self.theme.bg_card_hover
                    } else {
                        self.theme.bg_pill
                    };
                    let border_color = if is_active {
                        self.theme.accent_highlight
                    } else {
                        self.theme.border_subtle
                    };
                    let icon_color = if is_active {
                        self.theme.accent_highlight
                    } else {
                        self.theme.text_secondary
                    };
                    ep.rect_filled(eq_rect, CornerRadius::same(self.theme.radius_sm), bg);
                    ep.rect_stroke(
                        eq_rect,
                        CornerRadius::same(self.theme.radius_sm),
                        Stroke::new(1.0_f32, border_color),
                        egui::StrokeKind::Inside,
                    );
                    let icon_rect = eq_rect.shrink2(Vec2::new(3.5, 3.5));
                    crate::components::icons::draw_equalizer_sliders(ui, icon_rect, icon_color);
                    control_feedback(ui, &eq_resp, eq_rect, self.theme);
                    eq_resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            is_active,
                            tr!("Equalizer and audio DSP studio"),
                        )
                    });
                    if eq_resp.on_hover_text(tr!(Msg::SC6F366A8CAC51316)).clicked() {
                        events.open_eq_panel = true;
                    }

                    // 2. Audio Path / Bit-Perfect Inspector Button
                    let (ap_slot, ap_resp) =
                        ui.allocate_exact_size(Vec2::new(right_btn_w, row_h), Sense::click());
                    let ap_rect = Rect::from_center_size(ap_slot.center(), Vec2::new(26.0, 26.0));
                    let ap_p = ui.painter_at(ap_rect);
                    let ap_active = self.bit_perfect;
                    let ap_bg = if ap_resp.hovered() {
                        self.theme.bg_card_hover
                    } else if ap_active {
                        self.theme.bit_perfect_green.linear_multiply(0.12)
                    } else {
                        self.theme.bg_pill
                    };
                    let ap_border = if ap_active {
                        self.theme.bit_perfect_green
                    } else {
                        self.theme.border_subtle
                    };
                    let ap_color = if ap_active {
                        self.theme.bit_perfect_green
                    } else {
                        self.theme.text_secondary
                    };
                    ap_p.rect_filled(ap_rect, CornerRadius::same(self.theme.radius_sm), ap_bg);
                    ap_p.rect_stroke(
                        ap_rect,
                        CornerRadius::same(self.theme.radius_sm),
                        Stroke::new(1.0_f32, ap_border),
                        egui::StrokeKind::Inside,
                    );
                    crate::components::icons::draw_audio_path(
                        ui,
                        ap_rect.shrink2(Vec2::new(3.0, 3.0)),
                        ap_color,
                    );
                    control_feedback(ui, &ap_resp, ap_rect, self.theme);
                    ap_resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            ap_active,
                            tr!("Audio Path inspector"),
                        )
                    });
                    let _ = ap_resp.clone().on_hover_text(if ap_active {
                        tr!("Audio Path: 100% Bit-Perfect Direct — click to inspect signal flow")
                    } else {
                        tr!("Audio Path: DSP Alterations Active — click to inspect signal flow")
                    });
                    if ap_resp.clicked() {
                        events.open_bit_perfect = true;
                    }

                    // 3. Audio Zones & Multi-Room Hub Button
                    let (zone_slot, zone_resp) =
                        ui.allocate_exact_size(Vec2::new(right_btn_w, row_h), Sense::click());
                    let zone_rect =
                        Rect::from_center_size(zone_slot.center(), Vec2::new(26.0, 26.0));
                    let zone_p = ui.painter_at(zone_rect);
                    let zone_bg = if zone_resp.hovered() {
                        self.theme.bg_card_hover
                    } else {
                        self.theme.bg_pill
                    };
                    zone_p.rect_filled(
                        zone_rect,
                        CornerRadius::same(self.theme.radius_sm),
                        zone_bg,
                    );
                    zone_p.rect_stroke(
                        zone_rect,
                        CornerRadius::same(self.theme.radius_sm),
                        Stroke::new(1.0_f32, self.theme.border_subtle),
                        egui::StrokeKind::Inside,
                    );
                    crate::components::icons::draw_zones(
                        ui,
                        zone_rect.shrink2(Vec2::new(3.0, 3.0)),
                        self.theme.text_secondary,
                    );
                    control_feedback(ui, &zone_resp, zone_rect, self.theme);
                    zone_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Audio zones hub"))
                    });
                    let _ = zone_resp
                        .clone()
                        .on_hover_text(tr!("Audio Zones & Multi-Room Hub"));
                    if zone_resp.clicked() {
                        events.open_zones = true;
                    }

                    // 4. Sleep Timer Button (with preset popup)
                    let (tm_slot, tm_resp) =
                        ui.allocate_exact_size(Vec2::new(right_btn_w, row_h), Sense::click());
                    let tm_rect = Rect::from_center_size(tm_slot.center(), Vec2::new(26.0, 26.0));
                    let timer_active = self.sleep_timer_label.is_some();
                    let tm_icon_col = if timer_active {
                        self.theme.accent_warm
                    } else {
                        self.theme.text_secondary
                    };
                    let tm_p = ui.painter_at(tm_rect);
                    let tm_bg = if tm_resp.hovered() {
                        self.theme.bg_card_hover
                    } else if timer_active {
                        self.theme.accent_warm.linear_multiply(0.18)
                    } else {
                        self.theme.bg_pill
                    };
                    let tm_border = if timer_active {
                        self.theme.accent_warm
                    } else {
                        self.theme.border_subtle
                    };
                    tm_p.rect_filled(tm_rect, CornerRadius::same(self.theme.radius_sm), tm_bg);
                    tm_p.rect_stroke(
                        tm_rect,
                        CornerRadius::same(self.theme.radius_sm),
                        Stroke::new(1.0_f32, tm_border),
                        egui::StrokeKind::Inside,
                    );
                    crate::components::icons::draw_clock(
                        ui,
                        tm_rect.shrink2(Vec2::new(3.0, 3.0)),
                        tm_icon_col,
                    );

                    let menu_id = ui.make_persistent_id("sleep_timer_menu");
                    let mut menu_open = ui.data(|d| d.get_temp::<bool>(menu_id).unwrap_or(false));
                    if tm_resp.clicked() {
                        menu_open = !menu_open;
                    }
                    let hover_text = match self.sleep_timer_label {
                        Some(l) => tr_args!("Sleep timer: {label}", "label" => l),
                        None => "Sleep timer".to_string(),
                    };
                    control_feedback(ui, &tm_resp, tm_rect, self.theme);
                    tm_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, hover_text.clone())
                    });
                    let _ = tm_resp.clone().on_hover_text(hover_text);

                    if menu_open {
                        let popup_pos = tm_rect.left_bottom() + Vec2::new(0.0, 6.0);
                        let mut close = false;
                        let mut popup_rect: Option<Rect> = None;
                        egui::Area::new(menu_id.with("popup"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(popup_pos)
                            .show(ui.ctx(), |ui| {
                                egui::Frame::popup(ui.style()).show(ui, |ui| {
                                    ui.set_min_width(170.0);
                                    ui.label(
                                        egui::RichText::new(tr!("Sleep Timer"))
                                            .strong()
                                            .color(self.theme.text_primary),
                                    );
                                    let fade_id = menu_id.with("fade");
                                    let mut fade =
                                        ui.data(|d| d.get_temp::<bool>(fade_id).unwrap_or(false));
                                    ui.checkbox(&mut fade, tr!("Fade out over last 10 s"));
                                    ui.data_mut(|d| d.insert_temp(fade_id, fade));
                                    for (label, secs) in [
                                        ("5 minutes", 300.0),
                                        ("15 minutes", 900.0),
                                        ("30 minutes", 1800.0),
                                        ("1 hour", 3600.0),
                                    ] {
                                        if ui.button(label).clicked() {
                                            events.sleep_timer_request = Some(if fade {
                                                SleepTimerRequest::AfterSecondsFade(secs)
                                            } else {
                                                SleepTimerRequest::AfterSeconds(secs)
                                            });
                                            close = true;
                                        }
                                    }
                                    if ui.button(tr!(Msg::S3063E1ABD1649A75)).clicked() {
                                        events.sleep_timer_request =
                                            Some(SleepTimerRequest::EndOfTrack);
                                        close = true;
                                    }
                                    if timer_active
                                        && ui.button(tr!(Msg::SA8495B8E4DE244CE)).clicked()
                                    {
                                        events.sleep_timer_request = Some(SleepTimerRequest::Off);
                                        close = true;
                                    }
                                });
                                popup_rect = Some(ui.min_rect());
                            });

                        let clicked_elsewhere = ui.input(|i| i.pointer.any_click())
                            && !tm_resp.hovered()
                            && !popup_rect
                                .map(|r| ui.rect_contains_pointer(r))
                                .unwrap_or(false);
                        if close || clicked_elsewhere {
                            menu_open = false;
                        }
                    }
                    ui.data_mut(|d| d.insert_temp(menu_id, menu_open));
                });
            },
        );
    }
}
