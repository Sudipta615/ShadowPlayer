//! Floating playlist manager window: create, rename, reorder and delete
//! playlists and their tracks.
//!
//! Façade: state/actions and the window shell live here; the header/create
//! card (`header`), playlists list (`left`), and contents panel (`right`)
//! are submodules.

use domain::ids::{PlaylistId, TrackId};
use domain::models::{Playlist, Track};
use eframe::egui::{self, Vec2};

use crate::theme::Theme;

mod header;
mod left;
mod right;

/// State for the floating playlist manager window.
#[derive(Default)]
pub struct PlaylistEditorState {
    pub is_open: bool,
    /// Buffer for the "new playlist" name field.
    pub new_name: String,
    /// Id of the playlist currently being renamed (inline edit).
    pub rename_id: Option<PlaylistId>,
    pub rename_buf: String,
    /// Playlist whose contents are shown on the right-hand side.
    pub selected: Option<PlaylistId>,
    /// Search text used to find tracks to add.
    pub search: String,
    /// Cache of the last search string so filtering only runs when it changes.
    search_cache: String,
    /// Format used by the next export.
    pub export_format: library::PlaylistFormat,
    /// Playlist selected in the "link another playlist" picker.
    pub link_target: Option<PlaylistId>,
    /// Whether the studio was open last frame. Used to move the keyboard
    /// focus into the name field exactly once, when it opens.
    was_open: bool,
    /// Tracks matching the current search (from the shared
    /// `search::SearchIndex`, so this box and the main search agree).
    results: Vec<Track>,
}

impl PlaylistEditorState {
    /// Open the manager, optionally preselecting a playlist.
    pub fn open(&mut self, selected: Option<PlaylistId>) {
        self.is_open = true;
        if selected.is_some() {
            self.selected = selected;
        }
    }
}

#[derive(Default)]
pub struct PlaylistEditorActions {
    pub create: Option<String>,
    pub rename: Option<(PlaylistId, String)>,
    pub delete: Option<PlaylistId>,
    pub add_track: Option<(PlaylistId, TrackId)>,
    pub remove_track: Option<(PlaylistId, TrackId)>,
    /// Move a track from one playlist position to another.
    pub move_track: Option<(PlaylistId, usize, usize)>,
    /// The user picked a different playlist; the caller should load its tracks.
    pub select_changed: Option<PlaylistId>,
    /// Export the selected playlist in this format.
    pub export: Option<library::PlaylistFormat>,
    /// Include another playlist as an entry (`playlist`, `linked playlist`).
    pub link_playlist: Option<(PlaylistId, PlaylistId)>,
}

/// Floating playlist manager: create / rename / delete playlists and add or
/// remove tracks. Returns the actions the caller should apply to the database.
const MAX_SEARCH_RESULTS: usize = 60;

pub fn show_playlist_editor(
    ctx: &egui::Context,
    state: &mut PlaylistEditorState,
    playlists: &[Playlist],
    library_tracks: &[Track],
    playlist_tracks: &[Track],
    theme: &Theme,
    search_index: &search::SearchIndex,
) -> PlaylistEditorActions {
    let mut actions = PlaylistEditorActions::default();
    if !state.is_open {
        // Reset the "was open" flag, so the next time the dialog opens it
        // takes the keyboard focus again.
        state.was_open = false;
        return actions;
    }

    let mut is_open = state.is_open;
    // A stable id, so the keyboard focus can be parked in the name field when
    // the studio opens.
    let new_name_field_id = egui::Id::unique("playlist_editor_new_name");

    let closed = crate::dialog::show_modal(
        ctx,
        "playlist_editor",
        &tr!("Playlist Studio"),
        760.0,
        theme,
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

            header::render_header(ui, theme);
            header::render_create_card(ui, state, theme, &mut actions, new_name_field_id);

            ui.add_space(2.0);

            // ── 3. Two-Column Workspace ───────────────────────────────────────
            ui.horizontal_top(|ui| {
                let col_w = (ui.available_width() * 0.36).max(210.0);

                left::render_playlist_list(
                    ui,
                    state,
                    playlists,
                    playlist_tracks,
                    theme,
                    &mut actions,
                    col_w,
                );

                ui.separator();

                right::render_contents(
                    ui,
                    state,
                    playlists,
                    library_tracks,
                    playlist_tracks,
                    theme,
                    &mut actions,
                    search_index,
                );
            });
        },
    );
    if closed {
        is_open = false;
    }

    // Move the focus into the dialog when it opens, so the user can start
    // typing a name straight away.
    if is_open && !state.was_open {
        ctx.memory_mut(|m| m.request_focus(new_name_field_id));
    }
    state.was_open = is_open;

    state.is_open = is_open;
    actions
}
