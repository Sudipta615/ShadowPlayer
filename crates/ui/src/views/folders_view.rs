use std::path::PathBuf;

use database::{FavoritesRepo, ScanRootsRepo, TrackRepo};
use domain::models::Track;
use eframe::egui;
use playback::PlaybackCoordinator;

use crate::components::folders_panel::FoldersView;
use crate::services::{ArtworkService, ImportKind, ScannerService};
use crate::state::LibraryState;
use crate::theme::Theme;

#[allow(clippy::too_many_arguments)]
pub fn render_folders_view(
    ui: &mut egui::Ui,
    library_state: &mut LibraryState,
    scanner_service: &mut ScannerService,
    coordinator: &mut PlaybackCoordinator,
    artwork_service: &mut ArtworkService,
    current_track: Option<&Track>,
    theme: &Theme,
    scan_roots_repo: &ScanRootsRepo,
    track_repo: &TrackRepo,
    favorites_repo: &FavoritesRepo,
    import_active: bool,
    on_start_scan: impl FnOnce(PathBuf),
    mut on_import: impl FnMut(ImportKind),
) -> bool {
    if let Some(ref folder) = library_state.selected_folder {
        let is_mismatched = library_state.folder_tracks.is_empty()
            || library_state
                .folder_tracks
                .first()
                .map(|t| !t.path.starts_with(folder))
                .unwrap_or(true);
        if is_mismatched {
            library_state.folder_tracks =
                track_repo.get_tracks_by_folder(folder).unwrap_or_default();
        }
    } else if !library_state.folder_tracks.is_empty() {
        library_state.folder_tracks.clear();
    }

    let fld_action = FoldersView {
        scan_roots: &library_state.scan_roots,
        selected_folder: &mut library_state.selected_folder,
        folder_tracks: &library_state.folder_tracks,
        new_folder_input: &mut library_state.new_folder_input,
        is_scanning: scanner_service.is_scanning(),
        scan_progress_text: scanner_service.progress_text(),
        active_track_id: current_track.map(|t| t.id),
        favorite_track_ids: &library_state.favorite_ids,
        artwork: artwork_service,
        collection_view: library_state.collection_view,
        import_active,
        theme,
    }
    .show(ui);

    if let Some(view) = fld_action.view_changed {
        library_state.collection_view = view;
    }

    // If a folder was just selected during this frame, immediately load its tracks.
    if let Some(ref folder) = library_state.selected_folder {
        let is_mismatched = library_state.folder_tracks.is_empty()
            || library_state
                .folder_tracks
                .first()
                .map(|t| !t.path.starts_with(folder))
                .unwrap_or(true);
        if is_mismatched {
            library_state.folder_tracks =
                track_repo.get_tracks_by_folder(folder).unwrap_or_default();
            ui.ctx().request_repaint();
        }
    }

    let show_stats = fld_action.show_stats;
    if fld_action.browse_folder {
        on_import(ImportKind::Folder);
    }
    if fld_action.import_files {
        on_import(ImportKind::Files);
    }
    if let Some(folder) = fld_action.add_folder {
        on_start_scan(folder);
    }
    if let Some(id) = fld_action.remove_folder {
        let _ = scan_roots_repo.remove(&id);
        library_state.scan_roots = scan_roots_repo.list().unwrap_or_default();
    }
    if let Some(folder) = fld_action.rescan_folder {
        scanner_service.start_scan(folder, library::ScanMode::Manual);
    }
    if let Some(folder) = fld_action.play_folder {
        let tracks = track_repo.get_tracks_by_folder(&folder).unwrap_or_default();
        if let Some(first) = tracks.first().cloned() {
            coordinator.play_track(first, Some(tracks));
        }
    }
    if let Some(folder) = fld_action.queue_folder {
        let tracks = track_repo.get_tracks_by_folder(&folder).unwrap_or_default();
        for t in tracks {
            coordinator.add_to_queue(t);
        }
    }
    if let Some(t_id) = fld_action.play_track {
        if let Some(t) = library_state
            .folder_tracks
            .iter()
            .find(|x| x.id == t_id)
            .cloned()
        {
            coordinator.play_track(t, Some(library_state.folder_tracks.clone()));
        }
    }
    if let Some(fav_id) = fld_action.toggle_favorite {
        library_state.toggle_favorite(favorites_repo, fav_id);
    }

    show_stats
}
