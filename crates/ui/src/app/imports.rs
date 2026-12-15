use super::*;

impl ShadowPlayerApp {
    /// Runs on the UI thread when the native picker returns.
    pub(super) fn handle_import_result(&mut self, result: ImportResult) {
        match result {
            ImportResult::Cancelled => {}
            ImportResult::Folder(path) => {
                // Folder imports become monitored roots (visible in Settings and
                // the Folders tab) and trigger a background scan.
                self.start_scan(path);
            }
            ImportResult::Files(paths) => {
                let mut imported = 0usize;
                let mut dirs: Vec<PathBuf> = Vec::new();

                for path in paths {
                    let is_cue = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("cue"))
                        .unwrap_or(false);

                    if is_cue {
                        if let Ok(cue_tracks) = metadata::extract_cue_metadata(&path) {
                            for meta in &cue_tracks {
                                if self.repos.track.upsert(&meta.track).is_ok() {
                                    imported += 1;
                                }
                            }
                        }
                        continue;
                    }

                    if self.import_file(&path).is_some() {
                        imported += 1;
                        if let Some(parent) = path.parent() {
                            dirs.push(parent.to_path_buf());
                        }
                    }
                }

                if imported > 0 {
                    for dir in dirs {
                        if !self.app_state.imported_dirs.contains(&dir) {
                            self.app_state.imported_dirs.insert(0, dir);
                        }
                    }
                    self.app_state.imported_dirs.truncate(24);
                    self.settings_dirty = true;
                    self.reload_library();
                    log::info!("Imported {} track(s) into the library", imported);
                    if imported > 0 {
                        self.toasts
                            .success(tr_args!("Imported {count} track(s) into the library", "count" => imported));
                    } else {
                        self.toasts.warning(tr!(Msg::SF20A9D80B386ACFE));
                    }
                }
            }
            ImportResult::Playlist(path) => {
                self.import_m3u_playlist(&path);
            }
            ImportResult::SavePath(path) => {
                self.write_pending_playlist_export(&path);
            }
            ImportResult::OrganizeDestination(path) => {
                self.organize.set_destination(Some(path));
            }
            ImportResult::ClapLibrary(path) => {
                self.open_clap_library(path);
            }
        }
    }

    /// Runs on the UI thread when the EQ curve worker returns.
    ///
    /// The curve is installed into the panel first and pushed to the engine
    /// with the targeted `push_imported_eq`, not `sync_chain_to_session`: an
    /// import must not reopen the output device or renegotiate the resampler.
    /// A failed parse leaves the previously active curve untouched and says
    /// why in a warning toast.
    pub(super) fn handle_preset_io_result(&mut self, event: PresetIoEvent) {
        match event {
            PresetIoEvent::Imported { path, curve } => {
                let graphic = curve.is_graphic();
                let points = curve.point_count();
                self.dsp_state.eq_panel.apply_imported_curve(&curve);
                self.dsp_state.push_imported_eq(&self.session);
                self.settings_dirty = true;
                let file = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("the selected file");
                self.toasts.success(tr_args!(
                    "Imported a {kind} {points}-point curve from {file}",
                    "kind" => if graphic { "graphic" } else { "parametric" },
                    "points" => points,
                    "file" => file
                ));
            }
            PresetIoEvent::Exported(path) => {
                self.toasts.success(tr_args!(
                    "Exported the EQ curve to {file}",
                    "file" => path.display().to_string()
                ));
            }
            PresetIoEvent::Cancelled => {}
            PresetIoEvent::Error(message) => {
                log::warn!("EQ curve import/export failed: {message}");
                self.toasts.warning(message);
            }
        }
    }

    /// Import one audio file into the library, resolving stable identity so a
    /// moved-but-already-known file keeps its id, play counts and favorites.
    /// Returns the track id on success.
    pub(super) fn import_file(&mut self, path: &std::path::Path) -> Option<domain::ids::TrackId> {
        if !library::scanner::is_supported_audio_path(path) {
            log::debug!("Skipping unsupported import: {:?}", path);
            return None;
        }

        match metadata::extract_metadata(path) {
            Ok(mut meta) => {
                // Imported files bypass the scanner, so resolve their identity
                // here too.
                let already_indexed = self.repos.track.get_by_path(path).ok().flatten().is_some();
                let path_derived_id = meta.track.id;
                if let Some(stable_id) = library::resolve_identity(
                    &self.repos.track,
                    path,
                    path_derived_id,
                    already_indexed,
                    library::identity::NewFileFacts {
                        title: &meta.track.title,
                        artist: &meta.track.artist,
                        duration_secs: meta.track.duration_secs,
                    },
                    &mut meta.track.content_hash,
                ) {
                    meta.track.id = stable_id;
                }
                if let Some((bytes, _mime)) = meta.embedded_artwork.as_ref() {
                    let _ = self
                        .services
                        .artwork
                        .manager()
                        .save_thumbnail(&meta.track.id, bytes);
                }
                let id = meta.track.id;
                match self.repos.track.upsert(&meta.track) {
                    Ok(()) => Some(id),
                    Err(e) => {
                        log::warn!("Could not index {:?}: {e}", path);
                        None
                    }
                }
            }
            Err(e) => {
                log::warn!("Could not read metadata for {:?}: {}", path, e);
                None
            }
        }
    }

    /// Open an M3U playlist: every referenced file is matched against the
    /// library, importing any that are missing, and the result becomes a new
    /// playlist (named after the file) in playlist order.
    pub(super) fn import_m3u_playlist(&mut self, path: &std::path::Path) {
        let mut parsed = match library::parse_playlist(path) {
            Ok(parsed) => parsed,
            Err(e) => {
                log::warn!("Could not read playlist {}: {e}", path.display());
                return;
            }
        };
        let Some(playlist_file) = parsed.drain(..).next() else {
            log::info!("Playlist {} had no entries", path.display());
            return;
        };
        let entries = playlist_file.entries;
        if entries.is_empty() {
            log::info!("Playlist {} had no entries", path.display());
            return;
        }

        let name = playlist_file
            .title
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| "Imported Playlist".to_string());

        let playlist = match self.repos.playlist.create(&name, Some("Imported playlist")) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("Could not create playlist '{name}': {e}");
                return;
            }
        };

        let mut added = 0usize;
        for entry in &entries {
            let track_id = match self.repos.track.get_by_path(&entry.path) {
                Ok(Some(t)) => Some(t.id),
                // Not in the library yet — index it now (this is what makes
                // "open a playlist from a friend" work for files you already
                // own but have not scanned).
                _ => self.import_file(&entry.path),
            };
            if let Some(id) = track_id {
                if self.repos.playlist.add_track(&playlist.id, &id).is_ok() {
                    added += 1;
                }
            }
        }

        log::info!(
            "Imported playlist '{name}': {added}/{} entries",
            entries.len()
        );
        if added == 0 {
            self.toasts
                .warning(tr_args!("'{name}' matched no files in the library", "name" => &name));
        } else {
            self.toasts.success(tr_args!(
                "Opened playlist '{name}' — {added} of {total} tracks",
                "name" => &name,
                "added" => added,
                "total" => entries.len()
            ));
        }
        self.reload_library();
    }

    /// Write the queued export to the path the user chose in the save dialog.
    pub(super) fn write_pending_playlist_export(&mut self, path: &std::path::Path) {
        let Some((_name, entries, format)) = self.pending_playlist_export.take() else {
            return;
        };
        // Prefer relative paths when the playlist lands on the same volume as
        // the music, so it survives being copied alongside the library.
        let text = library::write_playlist(format, &entries, path.parent());
        let success_message = tr_args!(
            "Exported {count} track(s) as {format} to {path}",
            "count" => entries.len(),
            "format" => format.label(),
            "path" => path.display().to_string()
        );
        // The save dialog chose the path on the UI thread; the write itself
        // belongs on the worker with the other file work.
        if !self.services.file_tasks.submit(FileTask::WriteText {
            path: path.to_path_buf(),
            contents: text,
            success_message,
        }) {
            self.toasts
                .warning(tr!("Could not start the background task"));
        }
    }
}

impl ShadowPlayerApp {
    /// Add an internet stream (radio URL) as a library track.
    ///
    /// The URL becomes the track's identity and path; duration/rate
    /// stay at the 0 = unknown sentinels and playback routes through
    /// the engine's remote-stream source. Re-adding the same URL
    /// replaces its title (same deterministic id).
    pub(super) fn add_stream_track(&mut self, url_raw: &str, name_raw: &str) {
        let url = url_raw.trim();
        let host = url
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("");
        let valid = (url.starts_with("http://") || url.starts_with("https://"))
            && !url.chars().any(|c| c.is_whitespace())
            && host.contains('.');
        if !valid {
            self.toasts
                .error(tr_args!("Not a valid stream URL: {url}", "url" => url));
            return;
        }
        let name = name_raw.trim();
        let title = if name.is_empty() {
            host.to_string()
        } else {
            name.to_string()
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let path = PathBuf::from(url);
        let track = Track {
            id: domain::ids::TrackId::from_canonical_path(&path),
            path,
            title,
            artist: "Internet radio".to_string(),
            album: host.to_string(),
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            duration_secs: 0.0,
            bpm: None,
            sample_rate: 0,
            channels: 0,
            format: "Stream".to_string(),
            bitrate_kbps: None,
            bit_depth: None,
            is_lossless: false,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: 0,
            mtime_unix_secs: now,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: now,
        };
        let title = track.title.clone();
        match self.repos.track.upsert(&track) {
            Ok(()) => {
                self.toasts
                    .success(tr_args!("Added stream “{title}”", "title" => &title));
                self.reload_library();
            }
            Err(e) => {
                log::warn!("Could not add stream {url}: {e}");
                self.toasts
                    .error(tr_args!("Could not add the stream: {error}", "error" => e));
            }
        }
    }

    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        // 5. Drag & Drop File / Folder Ingestion
        // Hover feedback first: while files hang over the window, say
        // what dropping will do instead of leaving the gesture silent.
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering_files {
            egui::Area::new(egui::Id::unique("drop_hover_overlay"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(&ctx.style_of(ctx.theme()))
                        .fill(self.theme.bg_card)
                        .stroke(egui::Stroke::new(1.0, self.theme.accent_highlight))
                        .corner_radius(egui::CornerRadius::same(self.theme.radius_lg))
                        .inner_margin(egui::Margin::symmetric(
                            self.theme.space_5xl as i8,
                            self.theme.space_3xl as i8,
                        ))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(tr!(
                                    "Drop music files or a folder to add them to your library"
                                ))
                                .font(crate::theme::font(15.0))
                                .color(self.theme.text_primary),
                            );
                        });
                });
        }

        let mut ignored = 0usize;
        ctx.input(|i| {
            for file in &i.raw.dropped_files {
                let path = file.path();
                if path.is_dir() {
                    self.start_scan(path.to_path_buf());
                } else if path.is_file() {
                    let is_cue = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("cue"))
                        .unwrap_or(false);
                    if is_cue {
                        match metadata::extract_cue_metadata(path) {
                            Ok(cue_tracks) => {
                                for meta in &cue_tracks {
                                    if let Err(e) = self.repos.track.upsert(&meta.track) {
                                        log::warn!(
                                            "Could not import {}: {e}",
                                            meta.track.path.display()
                                        );
                                        self.toasts.error(tr_args!(
                                            "Could not import {path}: {error}",
                                            "path" => meta.track.path.display(),
                                            "error" => e
                                        ));
                                    }
                                }
                                if let Some(first) = cue_tracks.first().map(|m| m.track.clone()) {
                                    let all_t = cue_tracks.into_iter().map(|m| m.track).collect();
                                    self.play_track(first, Some(all_t));
                                }
                                self.reload_library();
                            }
                            Err(e) => {
                                log::warn!("Could not import CUE sheet {}: {e}", path.display());
                                self.toasts
                                    .error(tr_args!("Could not import {path}: {error}", "path" => path.display(), "error" => e));
                            }
                        }
                    } else {
                        match metadata::extract_metadata(path) {
                            Ok(meta) => {
                                if let Err(e) = self.repos.track.upsert(&meta.track) {
                                    log::warn!(
                                        "Could not import {}: {e}",
                                        meta.track.path.display()
                                    );
                                    self.toasts.error(tr_args!(
                                        "Could not import {path}: {error}",
                                        "path" => meta.track.path.display(),
                                        "error" => e
                                    ));
                                }
                                self.play_track(meta.track.clone(), None);
                                self.reload_library();
                            }
                            Err(_) => ignored += 1,
                        }
                    }
                } else {
                    ignored += 1;
                }
            }
        });
        if ignored > 0 {
            self.toasts.warning(if ignored == 1 {
                tr_args!(
                    "Ignored {count} dropped file (not a supported music file)",
                    "count" => ignored
                )
            } else {
                tr_args!(
                    "Ignored {count} dropped files (not a supported music file)",
                    "count" => ignored
                )
            });
        }
    }
}
