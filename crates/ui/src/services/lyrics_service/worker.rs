//! File dialogs, disk reads and per-track preferences all run off the UI thread.
use super::{LyricsEntry, LyricsSource};
use database::{Database, SettingsRepo, TrackRepo};
use domain::ids::TrackId;
use std::path::{Path, PathBuf};

pub(crate) enum Request {
    Load,
    Choose,
    Automatic,
    Save(String),
}

pub(super) struct Outcome {
    pub entry: LyricsEntry,
    pub warning: Option<String>,
    pub read_tags: bool,
}

fn automatic(path: &Path) -> Outcome {
    let text = lyrics::read_sidecar(path);
    let read_tags = text.is_none();
    let entry = if let Some(text) = text {
        LyricsEntry::from_text(text, LyricsSource::Sidecar)
    } else if let Some(text) = metadata::extract_lyrics(path) {
        LyricsEntry::from_text(text, LyricsSource::Tag)
    } else {
        LyricsEntry::missing()
    };
    Outcome {
        entry,
        warning: None,
        read_tags,
    }
}

fn manual(path: &Path) -> Result<Outcome, String> {
    let text = lyrics::read_lyrics_file(path)
        .ok_or_else(|| tr!("Choose a readable, nonempty .lrc or .txt file up to 1 MiB."))?;
    Ok(Outcome {
        entry: LyricsEntry::from_text(text, LyricsSource::Manual),
        warning: None,
        read_tags: false,
    })
}

fn remember(repo: Option<&SettingsRepo>, key: &str, value: &str) -> Result<(), String> {
    if let Some(repo) = repo {
        repo.set_value(key, value)
            .map_err(|e| tr_args!("Could not save lyrics preference ({error})","error"=>e))?;
    }
    Ok(())
}

pub(super) fn run(
    db: Option<Database>,
    id: TrackId,
    path: PathBuf,
    had_lyrics: bool,
    request: Request,
    pick: impl FnOnce(&Path) -> Option<PathBuf>,
) -> Result<Option<Outcome>, String> {
    let repo = db.clone().map(SettingsRepo::new);
    let key = format!("lyrics.file.{id}");
    let explicit = !matches!(request, Request::Load);
    let mut outcome = match request {
        Request::Load => {
            let choice = repo.as_ref().map(|r| r.get_value(&key)).transpose();
            match choice {
                Ok(Some(Some(file))) if !file.is_empty() => manual(Path::new(&file))
                    .unwrap_or_else(|_| {
                        let mut found = automatic(&path);
                        found.warning = Some(tr!(
                            "Selected lyrics unavailable. Using automatic detection."
                        ));
                        found
                    }),
                Err(err) => {
                    log::warn!("Lyrics preference lookup failed: {err}");
                    automatic(&path)
                }
                _ => automatic(&path),
            }
        }
        Request::Choose => {
            let Some(file) = pick(&path) else {
                return Ok(None);
            };
            let found = manual(&file)?;
            let name = file
                .to_str()
                .ok_or_else(|| tr!("This file path cannot be saved."))?;
            remember(repo.as_ref(), &key, name)?;
            found
        }
        Request::Automatic => {
            remember(repo.as_ref(), &key, "")?;
            automatic(&path)
        }
        Request::Save(text) => {
            let sidecar = path.with_extension("lrc");
            if text.len() > 1024 * 1024 || text.contains('\0') {
                return Err(tr!(
                    "Choose a readable, nonempty .lrc or .txt file up to 1 MiB."
                ));
            }
            std::fs::write(&sidecar,text).map_err(|e|tr_args!("Could not write {path}: {error}", "path"=>sidecar.display(),"error"=>e))?;
            remember(repo.as_ref(), &key, "")?;
            automatic(&path)
        }
    };
    let has = outcome.entry.source.has_lyrics();
    if let Some(db) = db {
        if (has != had_lyrics || explicit) && TrackRepo::new(db).set_has_lyrics(&id, has).is_err() {
            outcome.warning = Some(tr!("Could not update the library lyrics flag."));
        }
    }
    Ok(Some(outcome))
}

pub(super) fn pick_file(track: &Path) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(tr!("Choose lyrics file"))
        .add_filter(tr!("Lyrics"), &["lrc", "txt", "LRC", "TXT"]);
    if let Some(parent) = track.parent() {
        dialog = dialog.set_directory(parent);
    }
    dialog.pick_file()
}
