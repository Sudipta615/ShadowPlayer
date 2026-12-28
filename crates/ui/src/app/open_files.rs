//! Resolve file-manager selections off the UI thread, in desktop order.
use super::*;
use database::TrackRepo;
use std::sync::mpsc::{self, TryRecvError};

#[derive(Default)]
pub(super) struct Selection {
    tracks: Vec<Track>,
    imported: bool,
    errors: Vec<(PathBuf, String)>,
}
pub(super) type Pending = mpsc::Receiver<Selection>;

impl ShadowPlayerApp {
    /// Both startup and a second process opening files enter here.
    pub fn open_files(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let repo = TrackRepo::new(self.repos.db.clone());
        let artwork = self.services.artwork.manager();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        // A newer selection supersedes the older worker's playback request.
        self.opening = Some(rx);
        if let Err(error) = std::thread::Builder::new()
            .name("open-music".into())
            .spawn(move || {
                let mut selection = Selection::default();
                for path in files {
                    if let Err(e) = selection.add(&path, &repo, &artwork) {
                        selection.errors.push((path, e.to_string()));
                    }
                }
                if tx.send(selection).is_ok() {
                    ctx.request_repaint();
                }
            })
        {
            self.opening = None;
            self.toasts.error(error.to_string());
        }
    }

    pub(super) fn poll_open_files(&mut self) {
        let Some(rx) = &self.opening else { return };
        let result = rx.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.opening = None;
        let Ok(selection) = result else {
            log::error!("Music import worker exited");
            return;
        };
        for (path, error) in selection.errors.into_iter().take(3) {
            self.toasts.error(tr_args!("Could not import {path}: {error}", "path" => path.display(), "error" => error));
        }
        if let Some(first) = selection.tracks.first().cloned() {
            self.play_track(first, Some(selection.tracks));
            if selection.imported {
                self.reload_library();
            }
        }
    }
}

impl Selection {
    fn add(
        &mut self,
        path: &std::path::Path,
        repo: &TrackRepo,
        artwork: &library::ArtworkManager,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !library::is_supported_audio_path(path) || !path.metadata()?.is_file() {
            return Err("Expected a supported music file".into());
        }
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
        {
            let tracks = metadata::extract_cue_metadata(path)?;
            if tracks.is_empty() {
                return Err("Empty CUE sheet".into());
            }
            for meta in tracks {
                repo.import_track(&meta.track)?;
                self.imported = true;
                self.tracks.push(meta.track);
            }
        } else if let Some(track) = repo.get_by_path(path)? {
            self.tracks.push(track);
        } else {
            let track = super::imports::index_file(path, repo, artwork)?;
            self.imported = true;
            self.tracks.push(track);
        }
        Ok(())
    }
}
