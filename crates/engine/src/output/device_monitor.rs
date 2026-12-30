//! Dynamic Audio Device Hotplug Monitoring.
//!
//! Periodically inspects available audio output endpoints for the active backend,
//! detects device arrivals (e.g. USB DAC plugged in) and removals (e.g. DAC unplugged),
//! and reports delta changes to the engine runtime for event emission and auto-recovery.

use config::AudioBackend;
use std::time::{Duration, Instant};

/// Result of polling audio device changes.
#[derive(Debug, Clone, Default)]
pub struct DeviceDelta {
    /// Newly discovered devices since last poll.
    pub connected: Vec<String>,
    /// Removed devices since last poll.
    pub disconnected: Vec<String>,
    /// Full snapshot of currently available device names.
    pub current_devices: Vec<String>,
    /// Whether the device list changed.
    pub changed: bool,
}

/// Dynamic monitor for audio output endpoint connectivity.
#[derive(Debug)]
pub struct DeviceMonitor {
    backend: AudioBackend,
    known_devices: Vec<String>,
    updates: Option<crossbeam::channel::Receiver<Vec<String>>>,
    last_poll: Option<Instant>,
    poll_interval: Duration,
}

impl Default for DeviceMonitor {
    fn default() -> Self {
        Self::new(AudioBackend::default(), Duration::from_secs(10))
    }
}

impl DeviceMonitor {
    /// Create a new device monitor for the given backend and polling interval.
    pub fn new(backend: AudioBackend, poll_interval: Duration) -> Self {
        let initial_devices = super::cpal_devices::enumerate_devices(backend);
        Self {
            backend,
            known_devices: initial_devices,
            updates: None,
            last_poll: Some(Instant::now()),
            poll_interval,
        }
    }

    /// Set the active audio backend.
    pub fn set_backend(&mut self, backend: AudioBackend) {
        if self.backend != backend {
            self.backend = backend;
            self.known_devices = super::cpal_devices::enumerate_devices(backend);
            self.last_poll = Some(Instant::now());
        }
    }

    /// Update the hotplug polling interval.
    pub fn set_poll_interval(&mut self, poll_interval: Duration) {
        self.poll_interval = poll_interval;
    }

    /// List currently known output devices.
    pub fn current_devices(&self) -> &[String] {
        &self.known_devices
    }

    /// Poll for device changes if `poll_interval` has elapsed, or if `force` is true.
    pub fn poll(&mut self, force: bool) -> Option<DeviceDelta> {
        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_poll {
                if now.duration_since(last) < self.poll_interval {
                    return None;
                }
            }
        }
        self.last_poll = Some(now);

        let (_, devices) = super::cpal_devices::output_snapshot(self.backend)?;
        Some(self.apply_snapshot(devices))
    }

    /// Each engine start gets its own bounded inbox. Replacing it disconnects
    /// the previous worker even on a rapid stop/start.
    pub(crate) fn subscribe(&mut self) -> crossbeam::channel::Sender<Vec<String>> {
        let (tx, rx) = crossbeam::channel::bounded(1);
        self.updates = Some(rx);
        tx
    }

    /// The engine tick must never call into an audio driver to enumerate devices.
    pub(crate) fn take_update(&mut self) -> Option<DeviceDelta> {
        let devices = self.updates.as_ref()?.try_recv().ok()?;
        if devices == self.known_devices {
            return None;
        }
        Some(self.apply_snapshot(devices))
    }

    fn apply_snapshot(&mut self, latest_devices: Vec<String>) -> DeviceDelta {
        let mut connected = Vec::new();
        for dev in &latest_devices {
            if !self.known_devices.contains(dev) {
                connected.push(dev.clone());
            }
        }

        let mut disconnected = Vec::new();
        for dev in &self.known_devices {
            if !latest_devices.contains(dev) {
                disconnected.push(dev.clone());
            }
        }

        let changed = !connected.is_empty() || !disconnected.is_empty();
        self.known_devices = latest_devices.clone();

        DeviceDelta {
            connected,
            disconnected,
            current_devices: latest_devices,
            changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> DeviceMonitor {
        DeviceMonitor {
            backend: AudioBackend::default(),
            known_devices: vec!["speaker".into()],
            updates: None,
            last_poll: None,
            poll_interval: Duration::ZERO,
        }
    }

    #[test]
    fn delayed_scan_keeps_cached_devices_and_delivers_one_change() {
        let mut monitor = monitor();
        let worker = monitor.subscribe();
        // The scan has not finished. Ticks must never wait for a message.
        for _ in 0..1000 {
            assert!(monitor.take_update().is_none());
        }
        assert_eq!(monitor.current_devices(), ["speaker"]);
        worker.try_send(vec!["usb".into()]).unwrap();
        assert!(worker.try_send(vec![]).unwrap_err().is_full());
        let change = monitor.take_update().unwrap();
        assert_eq!(change.connected, ["usb"]);
        assert_eq!(change.disconnected, ["speaker"]);
        assert_eq!(monitor.current_devices(), ["usb"]);
        assert!(monitor.take_update().is_none());
        worker.try_send(vec!["usb".into()]).unwrap();
        assert!(monitor.take_update().is_none());
    }

    #[test]
    fn restart_discards_old_scans_and_disconnects_old_monitor() {
        let mut monitor = monitor();
        let old = monitor.subscribe();
        old.try_send(vec!["stale".into()]).unwrap();
        let new = monitor.subscribe();
        assert!(old.try_send(vec![]).unwrap_err().is_disconnected());
        assert!(monitor.take_update().is_none());
        assert_eq!(monitor.current_devices(), ["speaker"]);
        new.try_send(vec![]).unwrap();
        assert_eq!(monitor.take_update().unwrap().disconnected, ["speaker"]);
        drop(monitor);
        assert!(new.try_send(vec![]).unwrap_err().is_disconnected());
    }
}
