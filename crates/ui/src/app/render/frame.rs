use super::super::*;

impl ShadowPlayerApp {
    pub(in crate::app) fn prepare_frame(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Windows/macOS create their SMTC/Now Playing objects from the HWND
        // (or NSWindow) on the first frame; Linux's MPRIS backend is already
        // running from `new()`.
        self.services.mpris.attach_window(frame);
        if self.applied_theme != Some(self.theme) {
            self.theme.apply(ctx);
            self.applied_theme = Some(self.theme);
        }

        // Theme fonts are separate from the Copy colour/layout Theme because
        // family names are heap strings. Only rebuild egui's font atlas when
        // the effective role mapping actually changes (apply, preview, revert,
        // reload, or import).
        let effective_fonts = self.theme_manager.effective_fonts();
        if self.applied_fonts.as_ref() != Some(&effective_fonts) {
            crate::theme::apply_theme_fonts(ctx, &effective_fonts);
            self.applied_fonts = Some(effective_fonts);
        }

        // Remember the live window size: this is what the next launch restores.
        let size = ctx.content_rect().size();
        if size.x > 0.0 && size.y > 0.0 {
            self.window_size = (size.x, size.y);
        }

        // Mini-player viewport transition. The normal geometry is kept aside so
        // restoring never lands at the mini player's 320x110 floor.
        if self.app_state.shell.mini_player && !self.mini_applied {
            self.normal_window_size = (
                self.window_size.0.max(1080.0),
                self.window_size.1.max(640.0),
            );
            self.mini_applied = true;
            let mini_size = Vec2::new(320.0, 110.0);
            #[cfg(target_os = "linux")]
            let mini_size = mini_size + Vec2::new(0.0, super::title_bar::HEIGHT);
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(mini_size));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(mini_size));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
        } else if !self.app_state.shell.mini_player && self.mini_applied {
            self.mini_applied = false;
            let (w, h) = self.normal_window_size;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(
                1080.0, 640.0,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                w.max(1080.0),
                h.max(640.0),
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::Normal,
            ));
            self.settings_dirty = true;
        }
    }
}
