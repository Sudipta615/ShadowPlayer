//! The database repositories the application façade hands to its features.
//!
//! `ShadowPlayerApp` used to hold fourteen repository handles as its own
//! fields. They are one collaborator, not fourteen pieces of app state, so
//! they live together here and the orchestrator composes them once. A field
//! is `pub(super)` because only the `app` module tree uses it; nothing outside
//! this module gets a repository handle.

use database::{
    AlbumRepo, ArtistRepo, Database, EqPresetsRepo, FavoritesRepo, GenreRepo, HistoryRepo,
    PlaylistRepo, ScanRootsRepo, ScrobbleRepo, SettingsRepo, SmartPlaylistRepo, TrackDspRepo,
    TrackRepo, ZoneRepo,
};

/// One handle per repository the UI reads and writes through.
pub(super) struct Repos {
    pub(super) db: Database,
    pub(super) track: TrackRepo,
    pub(super) track_dsp: TrackDspRepo,
    pub(super) playlist: PlaylistRepo,
    pub(super) favorites: FavoritesRepo,
    pub(super) history: HistoryRepo,
    pub(super) scrobble: ScrobbleRepo,
    pub(super) album: AlbumRepo,
    pub(super) artist: ArtistRepo,
    pub(super) genre: GenreRepo,
    pub(super) scan_roots: ScanRootsRepo,
    pub(super) settings: SettingsRepo,
    pub(super) smart_playlist: SmartPlaylistRepo,
    pub(super) eq_presets: EqPresetsRepo,
    pub(super) zone: ZoneRepo,
}

impl Repos {
    /// Open every repository on one shared database handle.
    pub(super) fn new(db: &Database) -> Self {
        Self {
            db: db.clone(),
            track: TrackRepo::new(db.clone()),
            track_dsp: TrackDspRepo::new(db.clone()),
            playlist: PlaylistRepo::new(db.clone()),
            favorites: FavoritesRepo::new(db.clone()),
            history: HistoryRepo::new(db.clone()),
            scrobble: ScrobbleRepo::new(db.clone()),
            album: AlbumRepo::new(db.clone()),
            artist: ArtistRepo::new(db.clone()),
            genre: GenreRepo::new(db.clone()),
            scan_roots: ScanRootsRepo::new(db.clone()),
            settings: SettingsRepo::new(db.clone()),
            smart_playlist: SmartPlaylistRepo::new(db.clone()),
            eq_presets: EqPresetsRepo::new(db.clone()),
            zone: ZoneRepo::new(db.clone()),
        }
    }
}
