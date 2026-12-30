use super::*;

impl ShadowPlayerApp {
    /// Apply one transport command from any controller (MPRIS, media keys,
    /// the loopback socket, or a future input source).
    pub(super) fn apply_transport_command(&mut self, ctx: &egui::Context, cmd: MprisCommand) {
        let outcome = crate::services::transport::apply_mpris_command(
            cmd,
            &mut crate::services::transport::TransportHost {
                session: &self.session,
                volume: self.app_state.playback.volume,
                coordinator: Some(&mut self.coordinator),
            },
        );
        if let Some(volume) = outcome.volume {
            self.app_state.playback.volume = volume;
            self.app_state.playback.is_muted = false;
            self.settings_dirty = true;
        }
        self.open_files(ctx, outcome.files);
        if outcome.raise {
            // A minimized window must be restored before focus means
            // anything; both commands are harmless on a visible window.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if outcome.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Bridge for the desktop and loopback controllers: drain transport
    /// requests and publish the current player state to both surfaces.
    pub(super) fn handle_mpris(&mut self, ctx: &egui::Context) {
        if !self.desktop_ctx_attached {
            if let Some(control) = &self.services.control {
                control.attach_context(ctx);
            }
            if self.services.mpris.is_active() {
                self.services.mpris.attach_context(ctx);
            }
            self.desktop_ctx_attached = true;
        }

        let track = self.coordinator.current_track();
        let track_id = track.map(|t| t.id);
        let playing = self.session.is_playing();
        let position_secs = self.session.position_secs_compensated() as f64;
        let rate = crate::services::transport::clamp_mpris_rate(self.session.speed() as f64);
        let repeat_mode = self.coordinator.repeat_mode();
        let shuffle = self.coordinator.is_shuffle();
        let key = MprisPublishKey {
            track_id,
            playing,
            volume_milli: (self.app_state.playback.volume.clamp(0.0, 1.0) * 1000.0).round() as u32,
            pos_quarter_secs: (position_secs.max(0.0) * 4.0).round() as u32,
            repeat_mode: repeat_mode as u8,
            shuffle,
            rate_hundredths: (rate * 100.0).round() as u16,
        };

        if self.mpris_last_key != Some(key) {
            let art_url = match track {
                Some(t) => {
                    if let Some((cached_id, cached_url)) = &self.mpris_art_cache {
                        if *cached_id == t.id {
                            cached_url.clone()
                        } else {
                            let p = self
                                .services
                                .artwork
                                .manager()
                                .get_cached_thumbnail_path(&t.id);
                            let url = if p.exists() {
                                Some(crate::services::mpris_service::artwork_file_url(&p))
                            } else {
                                None
                            };
                            self.mpris_art_cache = Some((t.id, url.clone()));
                            url
                        }
                    } else {
                        let p = self
                            .services
                            .artwork
                            .manager()
                            .get_cached_thumbnail_path(&t.id);
                        let url = if p.exists() {
                            Some(crate::services::mpris_service::artwork_file_url(&p))
                        } else {
                            None
                        };
                        self.mpris_art_cache = Some((t.id, url.clone()));
                        url
                    }
                }
                None => None,
            };
            let snapshot = MprisSnapshot {
                loaded: track.is_some(),
                playing,
                title: track.map(|t| t.title.clone()).unwrap_or_default(),
                artist: track.map(|t| t.artist.clone()).unwrap_or_default(),
                album: track.map(|t| t.album.clone()).unwrap_or_default(),
                length_secs: track.map(|t| t.duration_secs as f64).unwrap_or(0.0),
                position_secs,
                volume: self.app_state.playback.volume,
                loop_status: crate::services::transport::loop_status_mpris(repeat_mode).to_string(),
                shuffle,
                rate,
                art_url,
            };
            self.services.mpris.publish(snapshot.clone());
            if let Some(control) = &self.services.control {
                control.publish(snapshot);
            }
            self.mpris_last_key = Some(key);
        }

        if self.services.mpris.is_active() {
            while let Some(cmd) = self.services.mpris.try_recv() {
                self.apply_transport_command(ctx, cmd);
            }
        }
        while let Some(cmd) = self
            .services
            .control
            .as_ref()
            .and_then(|control| control.try_recv())
        {
            self.apply_transport_command(ctx, cmd);
        }
    }

    /// Advance the sleep timer. In `Duration` mode this counts down and pauses
    /// playback when it reaches zero; in `EndOfTrack` mode it pauses when the
    /// current track changes (or playback stops on its own).
    pub(super) fn update_sleep_timer(&mut self, ctx: &egui::Context) {
        let current_id = self.coordinator.current_track().map(|t| t.id);

        let Some(mut timer) = self.app_state.playback.sleep_timer.clone() else {
            self.prev_track_id = current_id;
            self.prev_playing = self.session.is_playing();
            return;
        };

        match timer.mode {
            SleepTimerMode::Duration => {
                let dt = ctx.input(|i| i.stable_dt).min(0.5) as f64;
                // Only count down while something is actually playing.
                if self.session.is_playing() {
                    timer.remaining -= dt;
                }
                if timer.remaining <= 0.0 {
                    // Restore the user's volume before pausing: the next
                    // playback must not inherit a faded level.
                    self.session
                        .set_volume(if self.app_state.playback.is_muted {
                            0.0
                        } else {
                            self.app_state.playback.volume
                        });
                    self.session.pause();
                    self.app_state.playback.sleep_timer = None;
                    log::info!("Sleep timer elapsed — playback paused");
                } else {
                    if timer.fade_secs > 0.0 {
                        let factor = (timer.remaining / timer.fade_secs).clamp(0.0, 1.0) as f32;
                        let target = if self.app_state.playback.is_muted {
                            0.0
                        } else {
                            self.app_state.playback.volume * factor
                        };
                        self.session.set_volume(target);
                    }
                    self.app_state.playback.sleep_timer = Some(timer);
                }
            }
            SleepTimerMode::EndOfTrack => {
                // We deliberately initialise on the first frame after enabling.
                let track_changed =
                    self.prev_track_id.is_some() && current_id != self.prev_track_id;
                if track_changed {
                    self.session.pause();
                    self.app_state.playback.sleep_timer = None;
                    log::info!("Sleep timer reached end of track — playback paused");
                } else if self.prev_playing && !self.session.is_playing() {
                    // Playback ended by itself; timer has done its job.
                    self.app_state.playback.sleep_timer = None;
                }
            }
        }

        self.prev_track_id = current_id;
        self.prev_playing = self.session.is_playing();
    }
}
