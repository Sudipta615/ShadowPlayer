//! Duplicate-track finder.
//!
//! Compare sampled fingerprint candidates byte for byte on a worker before
//! offering removal. Unreadable files and virtual tracks are never selected.

use domain::ids::TrackId;
use domain::models::Track;
use eframe::egui::{self, Color32, Vec2};

use crate::theme::Theme;

/// One set of byte-identical files.
#[derive(Debug, Clone, Default)]
pub struct DuplicateGroup {
    /// Prefer favorites, ratings, play count and then the oldest import.
    pub keep: Option<TrackId>,
    pub tracks: Vec<Track>,
}

impl DuplicateGroup {
    /// The copies marked for removal (every track but `keep`).
    pub fn removable(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| Some(t.id) != self.keep)
    }
}

/// Persistent (per-session) UI state for the finder.
#[derive(Debug, Default)]
pub struct DuplicatesState {
    pending: Option<std::sync::mpsc::Receiver<Result<Vec<DuplicateGroup>, String>>>,
    error: Option<String>,
    pub is_open: bool,
    pub groups: Vec<DuplicateGroup>,
    /// `true` once a scan has run, so an empty list means "no duplicates"
    /// rather than "not scanned yet".
    pub scanned: bool,
    /// Tracks the user actually wants removed (defaults to every extra copy).
    pub selected: std::collections::HashSet<TrackId>,
    /// Also delete the underlying files. Destructive, so off by default.
    pub delete_from_disk: bool,
}

fn identical(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<bool> {
    use std::io::Read;
    let mut left = std::fs::File::open(a)?;
    let mut right = std::fs::File::open(b)?;
    let size = left.metadata()?.len();
    if size == 0 || size != right.metadata()?.len() {
        return Ok(false);
    }
    let mut x = vec![0; 65536];
    let mut y = vec![0; 65536];
    loop {
        let n = left.read(&mut x)?;
        if n == 0 {
            return Ok(right.read(&mut y)? == 0);
        }
        right.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

fn verified(repo: database::TrackRepo) -> Result<Vec<DuplicateGroup>, String> {
    let mut result = Vec::new();
    for candidates in repo.find_duplicates().map_err(|e| e.to_string())? {
        let mut groups: Vec<Vec<Track>> = Vec::new();
        for t in candidates {
            if !t.path.is_file() {
                continue;
            }
            if let Some(g) = groups
                .iter_mut()
                .find(|g| identical(&g[0].path, &t.path).unwrap_or(false))
            {
                if !g.iter().any(|item| item.path == t.path) {
                    g.push(t)
                }
            } else {
                groups.push(vec![t])
            }
        }
        for tracks in groups.into_iter().filter(|g| g.len() > 1) {
            let keep = tracks
                .iter()
                .max_by_key(|t| {
                    (
                        t.is_favorite,
                        t.rating,
                        t.play_count,
                        std::cmp::Reverse(t.added_at),
                    )
                })
                .map(|t| t.id);
            result.push(DuplicateGroup { keep, tracks });
        }
    }
    result.sort_by_key(|g| std::cmp::Reverse(g.tracks.len()));
    Ok(result)
}
impl DuplicatesState {
    pub(crate) fn scan(&mut self, repo: database::TrackRepo) {
        self.is_open = true;
        if self.pending.is_some() {
            return;
        }
        self.groups.clear();
        self.selected.clear();
        self.scanned = false;
        self.error = None;
        self.delete_from_disk = false;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(verified(repo));
        });
    }

    /// Load fresh scan results, defaulting the selection to every extra copy.
    pub fn set_groups(&mut self, groups: Vec<DuplicateGroup>) {
        self.selected.clear();
        for g in &groups {
            for t in g.removable() {
                self.selected.insert(t.id);
            }
        }
        self.groups = groups;
        self.scanned = true;
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }
}

#[derive(Default)]
pub struct DuplicatesActions {
    /// Re-run the duplicate scan (the library may have changed).
    pub rescan: bool,
    /// Remove the selected tracks (from the library; see `delete_from_disk`).
    pub remove_selected: bool,
}

pub fn show_duplicates_modal(
    ctx: &egui::Context,
    state: &mut DuplicatesState,
    theme: &Theme,
) -> DuplicatesActions {
    let mut actions = DuplicatesActions::default();
    if !state.is_open {
        return actions;
    }

    let mut is_open = state.is_open;

    let closed = crate::dialog::show_modal(
        ctx,
        "duplicates",
        &tr!("Duplicate Tracks"),
        620.0,
        theme,
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_md);

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!(
                        "Files matched byte for byte. Choose which copy to keep."
                    ))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr!(Msg::S0095E23ABF1B93A9)).clicked() {
                        actions.rescan = true;
                    }
                });
            });

            ui.separator();

            let mut protect = None;
            if let Some(rx) = &state.pending {
                match rx.try_recv() {
                    Ok(Ok(groups)) => {
                        state.pending = None;
                        state.set_groups(groups);
                    }
                    Ok(Err(e)) => {
                        state.pending = None;
                        state.error = Some(e);
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        state.pending = None;
                        state.error = Some(tr!("Error"));
                    }
                    Err(_) => {
                        ui.spinner();
                        ctx.request_repaint_after(std::time::Duration::from_millis(150));
                        return;
                    }
                }
            }
            if let Some(e) = &state.error {
                ui.label(e);
                return;
            }
            if !state.scanned {
                ui.label(
                    egui::RichText::new(tr!("Press Rescan to look for duplicates."))
                        .font(crate::theme::font(12.5))
                        .color(theme.text_muted),
                );
            } else if state.groups.is_empty() {
                ui.label(
                    egui::RichText::new(tr!(
                        "No verified duplicates among readable, fingerprinted files."
                    ))
                    .font(crate::theme::font(12.5))
                    .color(theme.text_muted),
                );
            } else {
                // Flattened rows (group headers + one row per copy)
                // through show_rows: a library with thousands of
                // duplicate copies must not build a widget per copy
                // per frame. Track rows are two lines (title, path)
                // in a fixed 40px cell.
                let rows: Vec<(usize, Option<usize>)> = state
                    .groups
                    .iter()
                    .enumerate()
                    .flat_map(|(gi, group)| {
                        std::iter::once((gi, None)).chain(
                            group
                                .tracks
                                .iter()
                                .enumerate()
                                .map(move |(ti, _)| (gi, Some(ti))),
                        )
                    })
                    .collect();

                let groups = &state.groups;
                let selected = &mut state.selected;
                egui::ScrollArea::vertical()
                    .id_salt("duplicates_scroll")
                    .auto_shrink([false, false])
                    .max_height(300.0)
                    .show_rows(ui, 40.0, rows.len(), |ui, row_range| {
                        for row_idx in row_range {
                            let (gi, track_idx) = rows[row_idx];
                            let group = &groups[gi];
                            match track_idx {
                                None => {
                                    ui.label(
                                        egui::RichText::new(tr_args!(
                                            "Group {n} · {count} copies",
                                            "n" => gi + 1,
                                            "count" => group.tracks.len()
                                        ))
                                        .font(crate::theme::font(12.5))
                                        .strong()
                                        .color(theme.text_primary),
                                    );
                                }
                                Some(ti) => {
                                    let t = &group.tracks[ti];
                                    let is_keeper = Some(t.id) == group.keep;
                                    ui.horizontal(|ui| {
                                        ui.add_space(12.0);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing =
                                                    Vec2::new(theme.space_sm, 0.0);
                                                let mut checked = selected.contains(&t.id);
                                                let label = format!(
                                                    "{} — {}  ({:.0}s)",
                                                    t.title, t.artist, t.duration_secs
                                                );
                                                if is_keeper {
                                                    // The keeper is not removable.
                                                    ui.add_enabled(
                                                        false,
                                                        egui::Checkbox::new(&mut checked, label),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(tr!("keep"))
                                                            .font(crate::theme::font(11.0))
                                                            .color(theme.bit_perfect_green),
                                                    );
                                                } else {
                                                    if ui.small_button(tr!("keep")).clicked() {
                                                        protect = Some((gi, t.id));
                                                    }
                                                    if ui.checkbox(&mut checked, label).changed() {
                                                        if checked {
                                                            selected.insert(t.id);
                                                        } else {
                                                            selected.remove(&t.id);
                                                        }
                                                    }
                                                }
                                            });
                                            ui.label(
                                                egui::RichText::new(t.path.display().to_string())
                                                    .font(crate::theme::font(10.5))
                                                    .color(theme.text_muted),
                                            );
                                        });
                                    });
                                }
                            }
                        }
                    });
            }

            ui.separator();

            ui.horizontal(|ui| {
                if let Some((i, id)) = protect {
                    state.groups[i].keep = Some(id);
                    state.selected.remove(&id);
                }
                let n = state.selected_count();
                let can_remove = n > 0;
                let label = if state.delete_from_disk {
                    tr_args!("Delete {count} file(s) from disk", "count" => n)
                } else {
                    tr_args!("Remove {count} from library", "count" => n)
                };
                let fill = if state.delete_from_disk {
                    theme.accent_highlight
                } else {
                    theme.accent
                };
                let btn =
                    egui::Button::new(egui::RichText::new(label).color(Color32::WHITE)).fill(fill);
                if ui.add_enabled(can_remove, btn).clicked() {
                    actions.remove_selected = true;
                }

                ui.checkbox(
                    &mut state.delete_from_disk,
                    "Also delete the files from disk",
                );

                if state.delete_from_disk {
                    ui.label(
                        egui::RichText::new(tr!("This cannot be undone."))
                            .font(crate::theme::font(11.0))
                            .color(theme.accent_highlight),
                    );
                }
            });
        },
    );
    if closed {
        is_open = false;
    }

    state.is_open = is_open;
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_bytes_between_fingerprint_probes() {
        let dir = std::env::temp_dir().join(format!(
            "shadow-compare-{}-{}",
            std::process::id(),
            domain::ids::PlaylistId::new()
        ));
        std::fs::create_dir(&dir).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        let mut bytes = vec![1; 524288];
        std::fs::write(&a, &bytes).unwrap();
        std::fs::write(&b, &bytes).unwrap();
        assert!(identical(&a, &b).unwrap());
        bytes[90000] = 0;
        std::fs::write(&b, &bytes).unwrap();
        assert!(!identical(&a, &b).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
