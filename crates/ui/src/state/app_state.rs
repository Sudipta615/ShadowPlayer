//! Application state, split by feature instead of one flat field list.
//!
//! [`AppState`] used to be forty-five unrelated public fields on one struct:
//! navigation next to modal visibility next to volume, every view free to
//! touch any of them. Each concern now has its own owner below, and `AppState`
//! only composes them plus the few values that genuinely belong to the frame.

use crate::components::right_panel::RightTab;
use crate::components::sidebar::NavItem;
use crate::modals::edit_track_modal::EditTrackState;
use crate::modals::playlist_editor_modal::PlaylistEditorState;
use crate::state::sleep_timer::SleepTimer;
use domain::ids::{PlaylistId, TrackId};
use domain::models::{SortField, SortOrder, Track};

/// A destructive action parked until the user confirms it.
///
/// Deleting library rows, playlists, and the queue used to fire on the
/// click that requested it — one mis-click on a 16px trash icon was
/// unrecoverable. Call sites now park the action here; the app renders
/// one [`ConfirmRequest`] modal (see `app/modals.rs`) and executes only
/// on an explicit confirm.
#[derive(Debug, Clone)]
pub struct ConfirmRequest {
    pub title: String,
    pub message: String,
    /// Label of the destructive button ("Remove", "Delete", …).
    pub confirm_label: String,
    pub action: ConfirmAction,
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    /// Remove library rows (audio files themselves are not deleted).
    DeleteTracks(Vec<TrackId>),
    DeletePlaylist(PlaylistId),
    DeleteSmartPlaylist(PlaylistId),
    ClearQueue,
    /// Stage a picked backup as the pending restore for the next launch.
    RestoreStaged(std::path::PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualizerMode {
    #[default]
    Spectrum,
    Off,
}

/// Navigation and the shell: which page is active, what the frame shows, and
/// the two window modes.
pub struct ShellState {
    pub active_nav: NavItem,
    pub right_tab: RightTab,
    pub visualizer_mode: VisualizerMode,
    /// Wide layout: show the queue/lyrics drawer as a column.
    pub right_panel_visible: bool,
    /// Narrow layout: show the queue/lyrics drawer as a temporary overlay.
    pub right_overlay_open: bool,
    /// Single-window compact player mode.
    pub mini_player: bool,
    /// The full-screen Now Playing mode: the window gives itself over to the
    /// artwork, the visualiser and the lyrics.
    pub now_playing_full: bool,
    /// Keep the mini player above other windows (best-effort on Wayland).
    pub mini_always_on_top: bool,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            active_nav: NavItem::Home,
            right_tab: RightTab::Queue,
            visualizer_mode: VisualizerMode::Spectrum,
            right_panel_visible: true,
            right_overlay_open: false,
            mini_player: false,
            now_playing_full: false,
            mini_always_on_top: true,
        }
    }
}

/// The songs view: the query, the sort, and the table layout the user chose.
pub struct LibraryViewState {
    pub search_query: String,
    /// Set by the `/` and `Ctrl+F` shortcuts: move the keyboard focus to the
    /// search field on the next frame.
    pub focus_search: bool,
    pub current_sort: SortField,
    /// Ascending or descending, for the current sort field.
    pub current_sort_order: SortOrder,
    pub is_grid_view: bool,
    /// The song table's flexible column shares, persisted between launches.
    pub column_widths: crate::components::songs_table::ColumnWidths,
    /// Width of the fixed rating column, persisted between launches.
    pub rating_width: f32,
    /// Comfortable or compact song-table rows, persisted between launches.
    pub row_density: crate::components::songs_table::RowDensity,
    /// Named songs-table column layouts (Default, Casual, Audiophile, custom).
    pub column_presets: Vec<crate::components::songs_table::ColumnPreset>,
    /// Index of the active layout in `column_presets`.
    pub active_column_preset: usize,
    /// Name typed into the preset editor, not persisted.
    pub column_preset_name: String,
}

impl Default for LibraryViewState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            focus_search: false,
            current_sort: SortField::TrackNumber,
            current_sort_order: SortOrder::Ascending,
            is_grid_view: false,
            column_widths: Default::default(),
            rating_width: crate::components::songs_table::SongTablePrefs::default().rating_width,
            row_density: Default::default(),
            column_presets: crate::components::songs_table::ColumnPreset::builtins(),
            active_column_preset: 0,
            column_preset_name: String::new(),
        }
    }
}

/// Every modal and overlay's own state, and the action awaiting confirmation.
#[derive(Default)]
pub struct ModalState {
    /// The command palette is open.
    pub command_palette_open: bool,
    /// The command palette's own state: its query and the highlighted row.
    pub command_palette: crate::components::command_palette::CommandPaletteState,
    /// The loudness inspector.
    pub loudness_modal: crate::modals::loudness_modal::LoudnessModalState,
    /// The library statistics.
    pub library_stats_modal: crate::modals::library_stats_modal::LibraryStatsModalState,
    /// The local listening history: charts, streaks and export.
    pub listening_modal: crate::modals::listening_modal::ListeningModalState,
    /// The per-track DSP editor.
    pub track_dsp_modal: crate::modals::track_dsp_modal::TrackDspModalState,
    /// The scrobble log.
    pub scrobble_log_open: bool,
    /// The import-from-other-players dialog.
    pub import_playlists_modal: crate::modals::import_playlists_modal::ImportPlaylistsModalState,
    /// Acoustic alignment & speaker setup suite.
    pub speaker_setup_modal: crate::modals::speaker_setup_modal::SpeakerSetupModalState,
    /// Multi-zone audio playback and ZoneSwitch routing hub.
    pub zone_manager_modal: crate::modals::zones_modal::ZoneManagerModalState,
    /// A menu item asked for the playlist editor (create/manage playlists).
    pub open_playlist_editor: bool,
    /// Playlist manager floating window state.
    pub playlist_editor: PlaylistEditorState,
    /// Edit Song Info dialog state.
    pub edit_track: EditTrackState,
    pub track_properties_track: Option<Track>,
    pub track_properties_open: bool,
    pub bit_perfect_modal_open: bool,
    /// A destructive action awaiting confirmation, if any.
    pub pending_confirm: Option<ConfirmRequest>,
}

/// Transport-facing UI: the controls drawn around playback and their feedback.
pub struct PlaybackUiState {
    pub volume: f32,
    pub is_muted: bool,
    pub prev_volume: f32,
    /// Active sleep timer, if any.
    pub sleep_timer: Option<SleepTimer>,
    /// The queue panel asked to save the queue as a playlist; the app creates
    /// it (it owns the repository and the reload) after the drawer renders.
    pub queue_loudness_requested: bool,
    pub queue_save_requested: bool,
}

impl Default for PlaybackUiState {
    fn default() -> Self {
        Self {
            volume: 0.60,
            is_muted: false,
            prev_volume: 0.60,
            sleep_timer: None,
            queue_loudness_requested: false,
            queue_save_requested: false,
        }
    }
}

/// State of the shell that the frame reads, composed from its feature owners.
#[derive(Default)]
pub struct AppState {
    pub shell: ShellState,
    pub library: LibraryViewState,
    pub modals: ModalState,
    pub playback: PlaybackUiState,
    pub frame_count: u32,
    /// The user's own chain, saved the first time a track's own profile takes
    /// over, so the next track without one can have it back.
    pub dsp_global_snapshot: Option<crate::state::ChainPreset>,
    /// Directories that individual songs were imported from (newest first),
    /// surfaced under the import buttons in Settings.
    pub imported_dirs: Vec<std::path::PathBuf>,
    /// Inline lyrics editor draft for the right-hand Lyrics tab.
    pub lyrics_editor: crate::state::LyricsEditorState,
}
