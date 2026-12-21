//! Portable profiles are staged separately from ordinary autosaves. Only a
//! validated profile can replace the settings, in one transaction at startup.
use super::{settings_writer::Snapshot, ShadowPlayerApp};
use crate::state::chain_preset::ChainPreset;
use crate::theme::{LoadedTheme, ThemeFile};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::PathBuf, sync::mpsc};

const LIMIT: u64 = 8 * 1024 * 1024;
const STAGED: &str = "profile.pending";
const SKIN: &str = "profile.skin";
const BACKUP: &str = "profile.backup";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize)]
struct Profile {
    shadowplayer_profile: u32,
    theme: String,
    skin: Option<ThemeFile>,
    settings: Snapshot,
    // Presets have their own storage key and are skipped by DSP serialization.
    chains: Vec<ChainPreset>,
    #[serde(default)]
    curves: Vec<(String, crate::state::StoredCurve, bool)>,
}

impl Profile {
    fn portable(mut s: Snapshot, theme: String, skin: Option<ThemeFile>) -> Self {
        let chains = std::mem::take(&mut s.dsp.chain_presets);
        let mut p = Self {
            shadowplayer_profile: 1,
            theme,
            skin,
            settings: s,
            chains,
            curves: Vec::new(),
        };
        p.localize(Snapshot::default(), true);
        p
    }

    fn localize(&mut self, local: Snapshot, volume: bool) {
        let s = &mut self.settings;
        s.dirs = local.dirs;
        s.organize.destination = local.organize.destination;
        s.rack.last_library = local.rack.last_library;
        for preset in &mut s.rack.presets {
            preset.state = None;
        }
        s.app.selected_device = local.app.selected_device;
        if !volume {
            s.app.volume = local.app.volume;
            s.app.is_muted = local.app.is_muted;
        }
        s.eq.correction_ir_path = local.eq.correction_ir_path;
        for c in &mut self.chains {
            c.eq.correction_ir_path.clear();
        }
        let d = &mut s.dsp;
        let l = local.dsp;
        d.output_device = l.output_device;
        d.capture_device = l.capture_device;
        d.capture_path = l.capture_path;
        d.loudness_tag_path = l.loudness_tag_path;
        d.converter_output_dir = l.converter_output_dir;
        for (lane, old) in d.lanes.iter_mut().zip(l.lanes) {
            lane.source = old.source;
        }
        s.speakers.status_banner = None;
    }
    fn decode(input: &[u8]) -> Result<Box<Self>> {
        if input.len() as u64 > LIMIT {
            return Err("Profile exceeds 8 MiB".into());
        }
        let mut p: Box<Self> = serde_json::from_slice(input)?;
        let s = &p.settings;
        if p.shadowplayer_profile != 1
            || !(0.0..=1.0).contains(&s.app.volume)
            || s.eq.graphic_gains.len() > 64
            || s.eq.bands.len() > 256
            || s.dsp.voice_capacity > 4096
            || s.speakers.selected_idx >= s.speakers.speakers.len().max(1)
            || s.dsp.recommendation_batch_size > 100000
            || p.theme.len() > 256
        {
            return Err("Invalid or unsupported ShadowPlayer profile".into());
        }
        if p.curves.len() > 4096
            || p.curves
                .iter()
                .any(|(name, c, _)| name.trim().is_empty() || !(1..=256).contains(&c.point_count()))
        {
            return Err("Invalid EQ library in profile".into());
        }
        if let Some(t) = &mut p.skin {
            t.migrate_to_latest(&p.theme);
            LoadedTheme::from_theme_file(PathBuf::new(), t.clone())
                .map_err(|e| format!("{e:?}"))?;
        }
        Ok(p)
    }
}

enum Event {
    Review(Box<Profile>),
    Done(String),
    Pending(bool),
    Cancel,
}
#[derive(Default)]
pub(super) struct Transfer {
    rx: Option<mpsc::Receiver<std::result::Result<Event, String>>>,
    review: Option<Box<Profile>>,
    volume: bool,
    skin: Option<ThemeFile>,
    backup: bool,
    pending: bool,
}

fn read(path: &std::path::Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("File exceeds 8 MiB".into());
    }
    Ok(bytes)
}

impl Transfer {
    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Result<Event> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job().map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }
}

/// Apply the queued import before startup reads window and playback preferences.
pub fn commit_pending(
    repo: &database::SettingsRepo,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    if let Some(json) = repo.get_value(STAGED)?.filter(|s| !s.is_empty()) {
        let mut p: Profile = serde_json::from_str(&json)?;
        p.settings.dsp.chain_presets = p.chains;
        let mut rows = p.settings.rows()?;
        rows.extend([
            ("active_theme", p.theme),
            (SKIN, serde_json::to_string(&p.skin)?),
            (STAGED, String::new()),
        ]);
        let curves = p
            .curves
            .into_iter()
            .map(|(name, c, default)| Ok((name, c.to_json()?, default)))
            .collect::<Result<Vec<_>>>()?;
        repo.save_profile(&rows, &curves)?;
    }
    Ok(())
}

impl ShadowPlayerApp {
    pub(super) fn activate_profile(&mut self) -> Result<()> {
        let repo = &self.repos.settings;
        self.transfer.backup = repo.get_value(BACKUP)?.is_some();
        if let Some(json) = repo.get_value(SKIN)? {
            if let Some(t) = serde_json::from_str::<Option<ThemeFile>>(&json)? {
                let loaded = LoadedTheme::from_theme_file(PathBuf::new(), t.clone())
                    .map_err(|e| format!("{e:?}"))?;
                let manager = &mut self.theme_manager;
                manager
                    .loaded_themes
                    .retain(|item| item.metadata.id != loaded.metadata.id);
                manager.loaded_themes.insert(0, loaded);
                manager.theme_names = manager
                    .loaded_themes
                    .iter()
                    .map(|t| t.metadata.name.clone())
                    .collect();
                self.transfer.skin = Some(t);
            }
        }
        Ok(())
    }

    pub(super) fn profile_controls(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        if let Some(rx) = &self.transfer.rx {
            match rx.try_recv() {
                Ok(Ok(Event::Review(p))) => {
                    self.transfer.review = Some(p);
                    self.transfer.volume = false;
                }
                Ok(Ok(Event::Done(msg))) => {
                    self.toasts.success(msg);
                }
                Ok(Ok(Event::Pending(pending))) => {
                    self.transfer.pending = pending;
                }
                Ok(Ok(Event::Cancel)) => {}
                Ok(Err(e)) => {
                    self.toasts.error(e);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    return;
                }
                Err(_) => {
                    self.toasts.error(tr!("Error"));
                }
            }
            self.transfer.rx = None;
        }
        let db = self.repos.db.clone();
        if self.transfer.pending {
            ui.label(tr!("Restart ShadowPlayer to apply settings."));
            if ui.button(tr!("Cancel")).clicked() {
                self.transfer.start(ctx, move || {
                    database::SettingsRepo::new(db).set_value(STAGED, "")?;
                    Ok(Event::Pending(false))
                });
            }
            return;
        }
        if let Some(p) = &self.transfer.review {
            ui.label(format!(
                "{} · {} · {} EQ · {} DSP",
                p.theme,
                p.settings.app.locale,
                p.settings.eq.custom_presets.len() + p.curves.len(),
                p.chains.len()
            ));
            ui.checkbox(
                &mut self.transfer.volume,
                format!("{} {:.0}%", tr!("Volume"), p.settings.app.volume * 100.),
            );
            ui.label(tr!("Local devices and paths stay on this computer."));
            if ui.button(tr!("Cancel")).clicked() {
                self.transfer.review = None;
                return;
            }
            if ui.button(tr!("Apply on restart")).clicked() {
                let Some(mut p) = self.transfer.review.take() else {
                    return;
                };
                let local = self.settings_snapshot();
                let volume = self.transfer.volume;
                let theme = self.theme_manager.active_id.clone();
                self.transfer.start(ctx, move || {
                    let repo = database::SettingsRepo::new(db);
                    let backup = Profile {
                        shadowplayer_profile: 1,
                        theme,
                        skin: repo
                            .get_value(SKIN)?
                            .map(|j| serde_json::from_str(&j))
                            .transpose()?
                            .flatten(),
                        chains: local.dsp.chain_presets.clone(),
                        curves: Vec::new(),
                        settings: local,
                    };
                    let previous = serde_json::to_string(&backup)?;
                    p.localize(backup.settings, volume);
                    repo.save_batch(&[(BACKUP, previous), (STAGED, serde_json::to_string(&p)?)])?;
                    Ok(Event::Pending(true))
                });
            }
            return;
        }
        if ui.button(tr!("Export settings")).clicked() {
            let s = self.settings_snapshot();
            let theme = self.theme_manager.active_id.clone();
            let path = self
                .theme_manager
                .loaded_themes
                .iter()
                .find(|t| t.metadata.id == theme || t.metadata.name == theme)
                .map(|t| t.path.clone());
            let embedded = self.transfer.skin.clone();
            self.transfer.start(ctx, move || {
                let Some(path_out) = rfd::FileDialog::new()
                    .set_file_name("ShadowPlayer.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                else {
                    return Ok(Event::Cancel);
                };
                let skin = match path {
                    Some(path) if path.as_os_str().is_empty() => embedded,
                    Some(path) => Some(serde_json::from_slice(&read(&path)?)?),
                    None => None,
                };
                let mut p = Profile::portable(s, theme, skin);
                for row in database::EqPresetsRepo::new(db).list()? {
                    if row.source != database::SOURCE_BUILTIN {
                        p.curves.push((
                            row.name,
                            crate::state::StoredCurve::from_json(&row.curve_json)?,
                            row.is_default,
                        ));
                    }
                }
                let data = serde_json::to_vec_pretty(&p)?;
                Profile::decode(&data)?;
                std::fs::write(path_out, data)?;
                Ok(Event::Done(tr!("Settings exported")))
            });
        } else if ui.button(tr!("Import settings")).clicked() {
            self.transfer.start(ctx, move || {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                else {
                    return Ok(Event::Cancel);
                };
                Ok(Event::Review(Profile::decode(&read(&path)?)?))
            });
        } else if self.transfer.backup && ui.button(tr!("Restore previous settings")).clicked() {
            self.transfer.start(ctx, move || {
                let repo = database::SettingsRepo::new(db);
                if let Some(json) = repo.get_value(BACKUP)? {
                    repo.set_value(STAGED, &json)?;
                    return Ok(Event::Pending(true));
                }
                Ok(Event::Cancel)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staged_profile_survives_autosave_and_runs_once() {
        let db = database::Database::in_memory().unwrap();
        let eq = database::EqPresetsRepo::new(db.clone());
        let repo = database::SettingsRepo::new(db);
        let mut s = Snapshot::default();
        s.dsp.chain_presets.push(ChainPreset::capture(
            "Studio",
            "",
            &Default::default(),
            &s.dsp,
        ));
        s.app.volume = 0.95;
        s.eq.preamp_db = -6.;
        let mut profile = Profile::portable(s, "obsidian".into(), None);
        let mut local = Snapshot::default();
        local.app.volume = 0.2;
        local.dsp.output_device = "Local DAC".into();
        profile.localize(local, false);
        profile.curves.push((
            "Headphones".into(),
            crate::state::StoredCurve::capture(&Default::default()),
            true,
        ));
        repo.set_value(STAGED, &serde_json::to_string(&profile).unwrap())
            .unwrap();
        repo.save_batch(&Snapshot::default().rows().unwrap())
            .unwrap();
        commit_pending(&repo).unwrap();
        assert_eq!(eq.default_preset().unwrap().unwrap().name, "Headphones");
        repo.set_value(STAGED, &serde_json::to_string(&profile).unwrap())
            .unwrap();
        commit_pending(&repo).unwrap();
        assert_eq!(eq.list().unwrap().len(), 1);
        assert_eq!(repo.load().unwrap().volume, 0.2);
        assert!(repo
            .get_value("dsp_settings")
            .unwrap()
            .unwrap()
            .contains("Local DAC"));
        assert!(repo
            .get_value("chain_presets")
            .unwrap()
            .unwrap()
            .contains("Studio"));
        assert_eq!(
            repo.get_value("active_theme").unwrap().as_deref(),
            Some("obsidian")
        );
        assert_eq!(repo.get_value(STAGED).unwrap().as_deref(), Some(""));
        repo.set_value("active_theme", "other").unwrap();
        commit_pending(&repo).unwrap();
        assert_eq!(
            repo.get_value("active_theme").unwrap().as_deref(),
            Some("other")
        );
    }
    #[test]
    fn profile_round_trip_preserves_sound_without_local_paths() {
        let mut s = Snapshot::default();
        s.eq.preamp_db = -4.5;
        s.dsp.room_enabled = true;
        s.dsp.lanes[2].source = Some("/private/song".into());
        s.dirs.push("/private/music".into());
        s.eq.correction_ir_path = "/private/filter".into();
        let p = Profile::portable(s, "obsidian".into(), None);
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("/private"));
        let p = Profile::decode(json.as_bytes()).unwrap();
        assert_eq!(p.settings.eq.preamp_db, -4.5);
        assert!(p.settings.dsp.room_enabled);
        assert_eq!(p.theme, "obsidian");
        assert!(Profile::decode(b"{}").is_err());
    }
}
