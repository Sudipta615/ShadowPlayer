//! One ordered writer owns retries. A newer complete profile always supersedes
//! an older failed one, so a late completion can never clear a newer edit.
use database::{Database, SettingsRepo};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Snapshot {
    pub app: domain::models::AppSettings,
    pub eq: crate::components::eq_panel::PersistentEqState,
    pub dsp: crate::components::settings_tab::SettingsTabState,
    pub dirs: Vec<std::path::PathBuf>,
    pub organize: crate::modals::OrganizePrefs,
    pub rack: crate::state::clap_rack::ClapRackPrefs,
    pub table: crate::components::songs_table::SongTablePrefs,
    pub speakers: crate::modals::SpeakerSetupModalState,
}

impl Snapshot {
    fn write(&self, repo: &SettingsRepo) -> Result<(), Box<dyn std::error::Error>> {
        repo.save_batch(&self.rows()?)?;
        Ok(())
    }
    pub(super) fn rows(&self) -> serde_json::Result<Vec<(&'static str, String)>> {
        use serde_json::to_string;
        Ok(vec![
            ("app_settings", to_string(&self.app)?),
            ("eq_settings", to_string(&self.eq)?),
            ("dsp_settings", to_string(&self.dsp)?),
            ("imported_file_dirs", to_string(&self.dirs)?),
            ("chain_presets", to_string(&self.dsp.chain_presets)?),
            ("organize_prefs", to_string(&self.organize)?),
            ("clap_rack", to_string(&self.rack)?),
            ("song_table_prefs", to_string(&self.table)?),
            ("speaker_setup_state", to_string(&self.speakers)?),
        ])
    }
}

pub(super) struct SettingsWriter {
    tx: Option<Sender<Box<Snapshot>>>,
    worker: Option<JoinHandle<()>>,
}

impl SettingsWriter {
    pub(super) fn new(db: Database) -> Self {
        let repo = SettingsRepo::new(db);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            run(rx, Duration::from_secs(2), |snapshot| snapshot.write(&repo))
        });
        Self {
            tx: Some(tx),
            worker: Some(worker),
        }
    }

    pub(super) fn submit(&self, snapshot: Snapshot) -> bool {
        let sent = self
            .tx
            .as_ref()
            .is_some_and(|tx| tx.send(Box::new(snapshot)).is_ok());
        if !sent {
            log::error!("Settings writer unavailable");
        }
        sent
    }
}

impl Drop for SettingsWriter {
    fn drop(&mut self) {
        // Closing the channel wakes both idle and retrying workers.
        self.tx.take();
        if self
            .worker
            .take()
            .is_some_and(|worker| worker.join().is_err())
        {
            log::error!("Settings writer panicked");
        }
    }
}

fn run(
    rx: Receiver<Box<Snapshot>>,
    delay: Duration,
    mut write: impl FnMut(&Snapshot) -> Result<(), Box<dyn std::error::Error>>,
) {
    while let Ok(mut current) = rx.recv() {
        loop {
            for newer in rx.try_iter() {
                current = newer;
            }
            match write(&current) {
                Ok(()) => break,
                Err(err) => log::warn!("Settings save failed, retrying: {err}"),
            }
            match rx.recv_timeout(delay) {
                Ok(newer) => current = newer,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    if let Err(err) = write(&current) {
                        log::error!("Final settings save failed: {err}");
                    }
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_without_another_ui_frame() {
        let (tx, rx) = mpsc::channel();
        tx.send(Box::default()).unwrap();
        let mut sender = Some(tx);
        let mut attempts = 0;
        run(rx, Duration::ZERO, |_| {
            attempts += 1;
            if attempts == 1 {
                return Err("busy".into());
            }
            sender.take();
            Ok(())
        });
        assert_eq!(attempts, 2);
    }

    #[test]
    fn newer_edit_supersedes_a_failed_write() {
        let (tx, rx) = mpsc::channel();
        tx.send(Box::default()).unwrap();
        let mut sender = Some(tx);
        let mut attempts = 0;
        run(rx, Duration::ZERO, |snapshot| {
            attempts += 1;
            if let Some(tx) = sender.take() {
                let mut newer = Box::<Snapshot>::default();
                newer.app.locale = "de".into();
                tx.send(newer).unwrap();
                return Err("busy".into());
            }
            assert_eq!(snapshot.app.locale, "de");
            Ok(())
        });
        assert_eq!(attempts, 2);
    }

    #[test]
    fn shutdown_flushes_the_latest_complete_profile() {
        let db = Database::in_memory().unwrap();
        let writer = SettingsWriter::new(db.clone());
        assert!(writer.submit(Snapshot::default()));
        let mut latest = Snapshot::default();
        latest.app.locale = "fr".into();
        assert!(writer.submit(latest));
        drop(writer);
        let repo = SettingsRepo::new(db);
        assert_eq!(repo.load().unwrap().locale, "fr");
        for key in [
            "eq_settings",
            "dsp_settings",
            "imported_file_dirs",
            "chain_presets",
            "organize_prefs",
            "clap_rack",
            "song_table_prefs",
            "speaker_setup_state",
        ] {
            assert!(repo.get_value(key).unwrap().is_some(), "{key}");
        }
    }
}
