//! The library's filesystem-watching runtime.
//!
//! Live watchers, the channel they report through, the debounce window, the
//! pending rescan queue and the repaint context are one mechanism: a watched
//! file changes, the event is debounced, a rescan is queued, and the idle UI
//! loop is woken. They lived as eight separate fields on `ShadowPlayerApp`,
//! where any subset could be moved out of sync with the others.

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui;

/// Watchers plus the state that turns their events into one debounced rescan.
pub(super) struct LibraryWatcherHub {
    /// Live watchers, one per scan root. Dropping one stops watching, so they
    /// must be kept alive for the life of the app.
    pub(super) watchers: Vec<library::LibraryWatcher>,
    /// Roots reported as changed by the watchers, drained on the UI thread.
    pub(super) rx: crossbeam::channel::Receiver<PathBuf>,
    /// Sender handed to each watcher (kept so watchers can be rebuilt).
    pub(super) tx: crossbeam::channel::Sender<PathBuf>,
    /// A watched root that changed, pending a debounced rescan.
    pub(super) pending: Option<(PathBuf, Instant)>,
    /// Watcher events are ignored until this instant. Our own file moves would
    /// otherwise look like external changes and start a needless rescan.
    pub(super) suppress_until: Option<Instant>,
    /// Roots still to scan (startup catch-up and watcher-triggered rescans).
    pub(super) scan_queue: std::collections::VecDeque<(PathBuf, library::ScanMode)>,
    /// Whether the next completed scan deserves a notification (user- or
    /// watcher-initiated) or should stay silent (startup catch-up).
    pub(super) toast_wanted: bool,
    /// Context used to wake the idle UI loop when a watched file changes.
    pub(super) wake_ctx: Option<egui::Context>,
}

impl LibraryWatcherHub {
    /// Coalesce pending requests without letting a watcher downgrade a manual rescan.
    pub(super) fn enqueue(&mut self, path: PathBuf, mode: library::ScanMode) {
        if let Some((_, pending)) = self.scan_queue.iter_mut().find(|(root, _)| root == &path) {
            if mode == library::ScanMode::Manual {
                *pending = mode;
            }
        } else {
            self.scan_queue.push_back((path, mode));
        }
    }

    /// Open the event channel. Watchers are attached later, once the saved
    /// roots are known.
    pub(super) fn new(wake_ctx: Option<egui::Context>) -> Self {
        let (tx, rx) = crossbeam::channel::unbounded();
        Self {
            watchers: Vec::new(),
            rx,
            tx,
            pending: None,
            suppress_until: None,
            scan_queue: std::collections::VecDeque::new(),
            toast_wanted: false,
            wake_ctx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use library::ScanMode::{Automatic, Manual};

    #[test]
    fn manual_rescan_takes_priority_over_automatic_requests() {
        let mut hub = LibraryWatcherHub::new(None);
        let root = PathBuf::from("album");
        hub.enqueue(root.clone(), Automatic);
        hub.enqueue(root.clone(), Manual);
        hub.enqueue(root.clone(), Automatic);
        assert_eq!(hub.scan_queue.pop_front(), Some((root, Manual)));
        assert!(hub.scan_queue.is_empty());
    }
}
