use super::*;

impl ShadowPlayerApp {
    /// Handle the app-wide keyboard shortcuts.
    ///
    /// Two subtleties shape this function, and both were wrong before:
    ///
    /// * `InputState::focused` is the *native window* focus — whether the OS is
    ///   delivering key presses to this window — not "a widget has focus".
    ///   Guarding on `!i.focused` therefore ran these bindings only while the
    ///   window was in the background, where the OS delivers no key events at
    ///   all. Space/K, J, L, M, S, R and the four arrows could never fire.
    /// * A focused text field owns the keyboard, and egui routes Space/Enter
    ///   to whatever widget holds focus. Both have to be left alone, or typing
    ///   "moon" into the search box would mute the player.
    pub(super) fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let text_focused = ctx.text_edit_focused();
        let widget_focused = ctx.memory(|m| m.focused()).is_some();
        // The track list owns the arrow keys while one of its rows holds
        // egui focus (a row is focused by clicking it). Everywhere else
        // the arrows keep their volume/seek meanings, and sliders/text
        // fields keep theirs — the focused widget id is the arbiter.
        let row_focused = self.library_state.focused_row_id.is_some()
            && ctx.memory(|m| m.focused()) == self.library_state.focused_row_id;

        ctx.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;

            // Ctrl/Cmd chords are explicit app commands, and none of them is a
            // key a text field wants, so they stay live even while a field has
            // focus.
            if ctrl && i.modifiers.alt {
                // Ctrl/Cmd+Alt+Up/Down steps the rating. It is checked first so
                // Alt does not fall through to the volume arrows below.
                if i.key_pressed(egui::Key::ArrowUp) {
                    self.step_target_rating(1);
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    self.step_target_rating(-1);
                }
            } else if ctrl {
                let rating_key = if i.key_pressed(egui::Key::Num0) {
                    Some(0)
                } else if i.key_pressed(egui::Key::Num1) {
                    Some(1)
                } else if i.key_pressed(egui::Key::Num2) {
                    Some(2)
                } else if i.key_pressed(egui::Key::Num3) {
                    Some(3)
                } else if i.key_pressed(egui::Key::Num4) {
                    Some(4)
                } else if i.key_pressed(egui::Key::Num5) {
                    Some(5)
                } else {
                    None
                };
                if let Some(rating) = rating_key {
                    self.rate_targets(rating);
                }

                if i.key_pressed(egui::Key::N) {
                    self.app_state.modals.open_playlist_editor = true;
                }
                if i.key_pressed(egui::Key::B) {
                    self.toggle_bit_perfect();
                }
                if i.key_pressed(egui::Key::P) {
                    self.app_state.shell.active_nav = NavItem::Settings;
                }
                if i.key_pressed(egui::Key::O) {
                    self.app_state.shell.active_nav = NavItem::Folders;
                }
                if i.key_pressed(egui::Key::E) {
                    self.dsp_state.eq_panel.is_open = !self.dsp_state.eq_panel.is_open;
                }
                if i.key_pressed(egui::Key::F) {
                    self.request_search_focus();
                }
                if i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::K) {
                    self.app_state.modals.command_palette_open = true;
                }
                // Ctrl+A selects the visible list — except in a text
                // field, where it keeps its select-all-text meaning.
                if i.key_pressed(egui::Key::A) && !text_focused {
                    self.select_all_displayed();
                }
            }

            if i.key_pressed(egui::Key::Escape) {
                // The full-screen Now Playing mode is the outermost surface:
                // Escape leaves it, and only then does the chain below run.
                if self.app_state.shell.now_playing_full {
                    self.set_now_playing_full(ctx, false);
                    return;
                }
                // The info popup is the topmost transient surface, so it takes
                // the press first: one Escape must not close it *and* the
                // layer behind it.
                if crate::components::info_box::dismiss_open_info_box(ctx) {
                    return;
                }
                self.dismiss_foreground_overlay();
            }

            // Track-list navigation while a row holds focus. Shift
            // extends the selection; Enter plays the cursor row; Delete
            // parks a guarded library removal. This block runs before
            // the plain-key guard below because Shift+Arrow must reach
            // it, and it returns nothing — the transport keys still work
            // while the list is focused.
            if row_focused && !text_focused && !ctrl && !i.modifiers.alt {
                let extend = i.modifiers.shift;
                if i.key_pressed(egui::Key::ArrowUp) {
                    self.move_list_cursor(-1, extend);
                } else if i.key_pressed(egui::Key::ArrowDown) {
                    self.move_list_cursor(1, extend);
                } else if i.key_pressed(egui::Key::Home) {
                    self.jump_list_cursor(0, extend);
                } else if i.key_pressed(egui::Key::End) {
                    self.jump_list_cursor(usize::MAX, extend);
                } else if i.key_pressed(egui::Key::PageUp) {
                    self.move_list_cursor(-10, extend);
                } else if i.key_pressed(egui::Key::PageDown) {
                    self.move_list_cursor(10, extend);
                } else if i.key_pressed(egui::Key::Enter) {
                    self.play_cursor_track();
                } else if i.key_pressed(egui::Key::Delete) {
                    self.park_delete_selection();
                }
            }

            // The plain transport keys. Ctrl/Cmd is excluded so `Ctrl+M` and
            // friends stay available to the OS, and Shift/Alt are excluded so
            // they keep their usual text-selection and window-management jobs.
            if ctrl || i.modifiers.shift || i.modifiers.alt || text_focused {
                return;
            }

            // Space also activates a focused widget (egui synthesises a click
            // for it), so leave it alone when something else holds focus.
            if !widget_focused && (i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::K)) {
                self.coordinator.toggle_play_pause();
            }
            if i.key_pressed(egui::Key::J) {
                self.coordinator.previous();
            }
            if i.key_pressed(egui::Key::Slash) {
                self.request_search_focus();
            }
            if i.key_pressed(egui::Key::F) {
                let next = !self.app_state.shell.now_playing_full;
                self.set_now_playing_full(ctx, next);
            }
            if i.key_pressed(egui::Key::L) {
                self.coordinator.next();
            }
            if i.key_pressed(egui::Key::M) {
                self.app_state.playback.is_muted = !self.app_state.playback.is_muted;
                let target_vol = if self.app_state.playback.is_muted {
                    0.0
                } else {
                    self.app_state.playback.volume
                };
                self.session.set_volume(target_vol);
                self.settings_dirty = true;
            }
            if i.key_pressed(egui::Key::S) {
                let new_shuffle = !self.coordinator.is_shuffle();
                self.coordinator.set_shuffle(new_shuffle);
                self.settings_dirty = true;
            }
            if i.key_pressed(egui::Key::R) {
                let next_mode = match self.coordinator.repeat_mode() {
                    domain::models::RepeatModeChoice::Off => domain::models::RepeatModeChoice::All,
                    domain::models::RepeatModeChoice::All => domain::models::RepeatModeChoice::One,
                    domain::models::RepeatModeChoice::One => domain::models::RepeatModeChoice::Off,
                };
                self.coordinator.set_repeat_mode(next_mode);
                self.settings_dirty = true;
            }
            if i.key_pressed(egui::Key::ArrowLeft) {
                let cur = self.session.position_secs_compensated();
                self.session.seek((cur - 5.0).max(0.0));
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                let cur = self.session.position_secs_compensated();
                let dur = self.session.duration_secs().max(1.0);
                self.session.seek((cur + 5.0).min(dur));
            }
            // Volume on the arrows — unless the track list owns them
            // this frame (handled above), in which case both must not fire.
            if i.key_pressed(egui::Key::ArrowUp) && !row_focused {
                self.app_state.playback.volume = (self.app_state.playback.volume + 0.05).min(1.0);
                self.app_state.playback.is_muted = false;
                self.session.set_volume(self.app_state.playback.volume);
                self.settings_dirty = true;
            }
            if i.key_pressed(egui::Key::ArrowDown) && !row_focused {
                self.app_state.playback.volume = (self.app_state.playback.volume - 0.05).max(0.0);
                self.app_state.playback.is_muted = false;
                self.session.set_volume(self.app_state.playback.volume);
                self.settings_dirty = true;
            }
        });
    }

    /// Flip the bit-perfect "Pure Direct" mode, bypassing the whole DSP chain.
    ///
    /// Enabling it also neutralises every stage that would alter the signal, so
    /// the toggle is the same in both directions.
    pub(super) fn toggle_bit_perfect(&mut self) {
        let cur_bp = self.session.bit_perfect();
        if !cur_bp {
            self.dsp_state.enter_pure_direct(&self.session);
        } else {
            // Put back the chain the bypass captured, rather than leaving the
            // mirror state off now that the engine is no longer bypassing.
            self.dsp_state.exit_pure_direct(&self.session);
        }
    }
}
