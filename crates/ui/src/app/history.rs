use super::*;

impl ShadowPlayerApp {
    pub(super) fn render_history_modals(&mut self, ctx: &egui::Context) {
        // The scrobble log.
        if self.app_state.modals.scrobble_log_open {
            let log_actions = crate::modals::scrobble_log_modal::show_scrobble_log_modal(
                ctx,
                &self.repos.scrobble,
                &self.theme,
            );
            if log_actions.closed {
                self.app_state.modals.scrobble_log_open = false;
            }
            if log_actions.open_listening {
                self.app_state.modals.scrobble_log_open = false;
                self.app_state.modals.listening_modal.open();
            }
        }

        // The listening history: the local answer to a scrobbling service.
        {
            let listening_actions = crate::modals::listening_modal::show_listening_modal(
                ctx,
                &mut self.app_state.modals.listening_modal,
                &self.repos.scrobble,
                &self.theme,
            );
            if listening_actions.close {
                self.app_state.modals.listening_modal.is_open = false;
            }
            if let Some(format) = listening_actions.export {
                // Reading the whole history and writing it out are both work
                // the frame must not wait on; the worker opens the picker.
                if !self
                    .services
                    .file_tasks
                    .submit(FileTask::ExportHistory(format))
                {
                    self.toasts
                        .warning(tr!("Could not start the background task"));
                }
            }
        }

        // Importing the playlists other players left behind.
        {
            let import_actions = crate::modals::import_playlists_modal::show_import_playlists_modal(
                ctx,
                &mut self.app_state.modals.import_playlists_modal,
                &self.library_state.all_tracks,
                &self.theme,
            );
            if !import_actions.selected.is_empty() {
                let selected = import_actions.selected.clone();
                let found = self.app_state.modals.import_playlists_modal.found.clone();
                let tracks = self.library_state.all_tracks.clone();
                let mut imported = 0;
                for index in selected {
                    let Some(playlist) = found.get(index) else {
                        continue;
                    };
                    let matched =
                        crate::modals::import_playlists_modal::matched_tracks(playlist, &tracks);
                    if matched.is_empty() {
                        continue;
                    }
                    let ids: Vec<domain::ids::TrackId> = matched.iter().map(|t| t.id).collect();
                    match self.repos.playlist.create(&playlist.name, Some("Imported")) {
                        Ok(created) => {
                            let mut added = true;
                            for id in &ids {
                                if self.repos.playlist.add_track(&created.id, id).is_err() {
                                    added = false;
                                    break;
                                }
                            }
                            if added {
                                imported += 1;
                            }
                        }
                        Err(e) => {
                            self.toasts.warning(
                                tr_args!("Could not import a playlist: {error}", "error" => e),
                            );
                        }
                    }
                }
                if imported > 0 {
                    self.toasts.success(if imported == 1 {
                        tr_args!("Imported {count} playlist", "count" => imported)
                    } else {
                        tr_args!("Imported {count} playlists", "count" => imported)
                    });
                }
                self.app_state.modals.import_playlists_modal.is_open = false;
            }
        }
    }
}
