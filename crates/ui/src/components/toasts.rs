//! Transient, self-dismissing notifications.
//!
//! Historically the app only reported the outcome of background work (scans,
//! imports, exports, destructive bulk edits) through the log, which the user
//! never sees. This is the visible feedback channel: a small stack of pills in
//! the bottom-centre that fade out on their own.
//!
//! Toasts are pointer-interactive but never steal keyboard focus: hovering
//! pauses a toast's expiry (so a long error can actually be read), the text
//! is selectable so a path in an error message can be copied, and each pill
//! carries a dismiss button. They still never block work behind them.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, Vec2};

use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    /// A failed user action. Distinct from `Warning` so a save that did
    /// not happen reads as an error (and stays on screen longer) rather
    /// than as advice.
    Error,
}

impl ToastKind {
    fn accent(self, theme: &Theme) -> Color32 {
        match self {
            ToastKind::Info => theme.info,
            ToastKind::Success => theme.bit_perfect_green,
            ToastKind::Warning => theme.accent_warm,
            ToastKind::Error => theme.destructive,
        }
    }

    /// How long this kind stays fully visible. Errors carry paths and
    /// reasons the user may need to act on, so they outstay a success pill.
    fn base_ttl(self) -> Duration {
        match self {
            ToastKind::Info | ToastKind::Success => DEFAULT_TTL,
            ToastKind::Warning => Duration::from_millis(5000),
            ToastKind::Error => Duration::from_millis(8000),
        }
    }
}

struct Toast {
    message: String,
    kind: ToastKind,
    ttl: Duration,
    /// Visible time accumulated so far. Pauses while hovered, so expiry
    /// is measured in time actually spent (not) reading the message.
    age: Duration,
    last_tick: Instant,
    hovered: bool,
}

impl Toast {
    fn tick(&mut self, now: Instant) {
        if !self.hovered {
            self.age += now.duration_since(self.last_tick);
        }
        self.last_tick = now;
    }

    fn expired(&self) -> bool {
        self.age >= self.ttl
    }
}

/// How long a toast stays fully visible before it starts fading.
const DEFAULT_TTL: Duration = Duration::from_millis(3200);
/// Length of the fade-out at the end of a toast's life.
const FADE: Duration = Duration::from_millis(450);

#[derive(Default)]
pub struct ToastState {
    items: Vec<Toast>,
}

impl ToastState {
    pub fn push(&mut self, kind: ToastKind, message: impl Into<String>) {
        let message = message.into();
        // Identical back-to-back messages (e.g. a flurry of import results)
        // collapse instead of stacking up.
        if let Some(last) = self.items.last_mut() {
            if last.message == message {
                last.age = Duration::ZERO;
                last.last_tick = Instant::now();
                return;
            }
        }
        // Never let a runaway producer grow the stack without bound.
        if self.items.len() >= 4 {
            self.items.remove(0);
        }
        // Longer messages get proportionally longer: a filesystem error
        // naming the path cannot be read in the time a "Saved" pill needs.
        let length_bonus = Duration::from_millis(((message.len() / 100).min(6) * 400) as u64);
        let now = Instant::now();
        self.items.push(Toast {
            ttl: kind.base_ttl() + length_bonus,
            message,
            kind,
            age: Duration::ZERO,
            last_tick: now,
            hovered: false,
        });
    }

    pub fn info(&mut self, message: impl Into<String>) {
        self.push(ToastKind::Info, message);
    }

    pub fn success(&mut self, message: impl Into<String>) {
        self.push(ToastKind::Success, message);
    }

    pub fn warning(&mut self, message: impl Into<String>) {
        self.push(ToastKind::Warning, message);
    }

    pub fn error(&mut self, message: impl Into<String>) {
        self.push(ToastKind::Error, message);
    }

    /// Drop expired toasts and report whether any remain (so the caller can
    /// keep the frame loop ticking while one is on screen).
    pub fn prune(&mut self) -> bool {
        let now = Instant::now();
        for toast in &mut self.items {
            toast.tick(now);
        }
        self.items.retain(|t| !t.expired());
        !self.items.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Draw the stack. No-op when there is nothing to show.
    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.items.is_empty() {
            return;
        }
        let now = Instant::now();
        for toast in &mut self.items {
            toast.tick(now);
        }

        let mut dismissed: Vec<usize> = Vec::new();
        egui::Area::new(egui::Id::unique("shadowplayer_toasts"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -78.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_sm);
                ui.vertical_centered(|ui| {
                    for (idx, t) in self.items.iter_mut().enumerate() {
                        let remaining = t.ttl.saturating_sub(t.age);
                        // Fade only over the final stretch of the lifetime.
                        let alpha = if remaining < FADE {
                            remaining.as_secs_f32() / FADE.as_secs_f32()
                        } else {
                            1.0
                        };
                        let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;

                        let accent = t.kind.accent(theme);
                        let fill = crate::theme::with_alpha(theme.bg_card, a.saturating_sub(30));
                        let border = crate::theme::with_alpha(accent, a);
                        let text = crate::theme::with_alpha(theme.text_primary, a);

                        let mut hovered = false;
                        egui::Frame::NONE
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0, border))
                            .corner_radius(CornerRadius::same(theme.radius_md))
                            .inner_margin(egui::Margin::symmetric(
                                theme.space_2xl as i8,
                                theme.space_lg as i8,
                            ))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Selectable so an error's path can be
                                    // copied into a bug report.
                                    let resp = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&t.message)
                                                .font(crate::theme::font(12.5))
                                                .color(text),
                                        )
                                        .selectable(true),
                                    );
                                    hovered |= resp.hovered();
                                    // An alert role, so a screen reader announces
                                    // the message instead of leaving it as a
                                    // silent label on the page.
                                    resp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Alert,
                                            true,
                                            t.message.clone(),
                                        )
                                    });

                                    let close_resp = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("×")
                                                .font(crate::theme::font(14.0))
                                                .color(text),
                                        )
                                        .min_size(Vec2::new(24.0, 24.0)),
                                    );
                                    hovered |= close_resp.hovered();
                                    close_resp.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            "Dismiss notification",
                                        )
                                    });
                                    if close_resp.clicked() {
                                        dismissed.push(idx);
                                    }
                                });
                            });
                        t.hovered = hovered;
                    }
                });
            });
        for idx in dismissed.into_iter().rev() {
            if idx < self.items.len() {
                self.items.remove(idx);
            }
        }
    }
}
