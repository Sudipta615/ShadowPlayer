//! Track-ordering and quick-filter tests.

use super::sort::apply_quick_filter;
use super::*;
use domain::ids::TrackId;
use std::path::PathBuf;

fn track(title: &str, artist: &str, album: &str, favorite: bool, duration: f32) -> Track {
    Track {
        id: TrackId::new(),
        path: PathBuf::from("/music/x.flac"),
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        genre: None,
        year: None,
        track_number: Some(1),
        disc_number: Some(1),
        duration_secs: duration,
        bpm: None,
        sample_rate: 44100,
        channels: 2,
        format: "FLAC".to_string(),
        bitrate_kbps: None,
        bit_depth: None,
        is_lossless: true,
        replaygain_track_db: None,
        replaygain_track_peak: None,
        replaygain_album_db: None,
        replaygain_album_peak: None,
        r128_loudness_lufs: None,
        file_size_bytes: 0,
        mtime_unix_secs: 0,
        mtime_nanos: 0,
        content_hash: None,
        file_id: None,
        is_favorite: favorite,
        rating: 0,
        has_lyrics: false,
        play_count: 0,
        skip_count: 0,
        last_played_at: None,
        added_at: 0,
    }
}

/// The numeric/text fields behind the newer column sorts, with untagged
/// tracks (year/bpm/bit depth `None`) sorting as 0 within their tiebreak.
#[test]
fn sorting_by_year_genre_plays_and_quality_fields() {
    let mut old = track("Old", "B", "Second", false, 1.0);
    old.year = Some(1970);
    old.genre = Some("Rock".to_string());
    old.play_count = 3;
    old.bit_depth = Some(16);
    let mut new = track("New", "A", "First", false, 1.0);
    new.year = Some(2024);
    new.genre = Some("Ambient".to_string());
    new.play_count = 50;
    new.bit_depth = Some(24);
    new.sample_rate = 96000;
    new.bpm = Some(128);
    let untagged = track("Untagged", "C", "Third", false, 1.0);

    let mut tracks = vec![new.clone(), untagged.clone(), old.clone()];
    sort_tracks(&mut tracks, SortField::Year, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Untagged", "Old", "New"]);

    let mut tracks = vec![new.clone(), untagged.clone(), old.clone()];
    sort_tracks(&mut tracks, SortField::Genre, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Untagged", "New", "Old"]);

    let mut tracks = vec![new.clone(), untagged.clone(), old.clone()];
    sort_tracks(&mut tracks, SortField::PlayCount, SortOrder::Descending);
    assert_eq!(titles(&tracks), ["New", "Old", "Untagged"]);

    let mut tracks = vec![old.clone(), new.clone()];
    sort_tracks(&mut tracks, SortField::SampleRate, SortOrder::Descending);
    assert_eq!(titles(&tracks), ["New", "Old"]);
    sort_tracks(&mut tracks, SortField::BitDepth, SortOrder::Descending);
    assert_eq!(titles(&tracks), ["New", "Old"]);
    sort_tracks(&mut tracks, SortField::Bpm, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Old", "New"]);
}

fn titles(tracks: &[Track]) -> Vec<&str> {
    tracks.iter().map(|t| t.title.as_str()).collect()
}

#[test]
fn sorting_is_case_insensitive_and_direction_aware() {
    let mut tracks = vec![
        track("banana", "Zed", "Beta", false, 3.0),
        track("Apple", "alpha", "alpha", false, 1.0),
        track("cherry", "Beta", "Gamma", false, 2.0),
    ];

    sort_tracks(&mut tracks, SortField::Title, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Apple", "banana", "cherry"]);

    sort_tracks(&mut tracks, SortField::Title, SortOrder::Descending);
    assert_eq!(titles(&tracks), ["cherry", "banana", "Apple"]);

    sort_tracks(&mut tracks, SortField::Artist, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Apple", "cherry", "banana"]);

    // Album used to compare case-sensitively, which put `Beta` before
    // `alpha` even though `alpha` comes first alphabetically.
    sort_tracks(&mut tracks, SortField::Album, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Apple", "banana", "cherry"]);

    sort_tracks(&mut tracks, SortField::Duration, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["Apple", "cherry", "banana"]);
}

#[test]
fn favorites_lead_in_both_directions() {
    let mut tracks = vec![
        track("one", "A", "A", false, 1.0),
        track("two", "A", "A", true, 1.0),
        track("three", "A", "A", false, 1.0),
    ];
    sort_tracks(&mut tracks, SortField::Favorite, SortOrder::Ascending);
    assert_eq!(tracks[0].title, "two");
    sort_tracks(&mut tracks, SortField::Favorite, SortOrder::Descending);
    assert_eq!(tracks[0].title, "two", "a favorite is never last");
}

#[test]
fn rating_sort_puts_five_stars_first_when_descending() {
    let mut tracks = vec![
        track("one", "A", "A", false, 1.0),
        track("two", "A", "A", false, 1.0),
        track("three", "A", "A", false, 1.0),
    ];
    tracks[0].rating = 2;
    tracks[1].rating = 5;
    // tracks[2] is deliberately unrated.
    sort_tracks(&mut tracks, SortField::Rating, SortOrder::Descending);
    assert_eq!(titles(&tracks), ["two", "one", "three"]);
    sort_tracks(&mut tracks, SortField::Rating, SortOrder::Ascending);
    assert_eq!(titles(&tracks), ["three", "one", "two"]);
}

#[test]
fn the_rating_chip_hides_unrated_tracks() {
    let mut tracks = vec![
        track("one", "A", "A", false, 1.0),
        track("two", "A", "A", false, 1.0),
        track("three", "A", "A", false, 1.0),
    ];
    tracks[1].rating = 3;
    let favorites = HashSet::new();
    apply_quick_filter(&mut tracks, &favorites, &[], QuickFilter::Rating);
    assert_eq!(titles(&tracks), ["two"]);
    assert!(tracks[0].rating > 0);
}

#[test]
fn for_you_keeps_the_engine_ranking_and_hides_other_tracks() {
    let mut state = LibraryState::default();
    let one = track("one", "A", "A", false, 1.0);
    let two = track("two", "A", "A", false, 2.0);
    let three = track("three", "A", "A", false, 3.0);
    let (one_id, two_id, three_id) = (one.id, two.id, three.id);
    state.all_tracks = vec![one, two, three];

    state.set_recommendation_ids(vec![three_id, one_id]);
    assert_eq!(titles(&state.recommended_tracks()), ["three", "one"]);

    // A played track drops out; the rest keeps its order.
    state.set_recommendation_ids(vec![one_id, three_id]);
    assert_eq!(titles(&state.recommended_tracks()), ["one", "three"]);

    state.clear_recommendation_ids();
    assert!(state.recommended_tracks().is_empty());

    // The empty filter must not fall through to the whole library.
    let mut tracks = state.all_tracks.clone();
    let favorites = HashSet::new();
    apply_quick_filter(&mut tracks, &favorites, &[], QuickFilter::ForYou);
    assert!(tracks.is_empty());

    let mut tracks = state.all_tracks.clone();
    apply_quick_filter(&mut tracks, &favorites, &[two_id], QuickFilter::ForYou);
    assert_eq!(titles(&tracks), ["two"]);
}

#[test]
fn recently_played_keeps_recency_order_regardless_of_global_sort() {
    let db = database::Database::in_memory().expect("in-memory DB");
    let track_repo = database::TrackRepo::new(db.clone());
    let history_repo = database::HistoryRepo::new(db.clone());
    let playlist_repo = database::PlaylistRepo::new(db.clone());
    let smart_repo = database::SmartPlaylistRepo::new(db.clone());
    let album_repo = database::AlbumRepo::new(db.clone());
    let artist_repo = database::ArtistRepo::new(db.clone());
    let genre_repo = database::GenreRepo::new(db.clone());

    let mut t1 = track("Alpha", "Artist A", "Album", false, 1.0);
    t1.path = PathBuf::from("/music/alpha.flac");
    let mut t77 = track("Zebra", "Artist Z", "Album", false, 1.0);
    t77.path = PathBuf::from("/music/zebra.flac");
    let mut now_secs = 1_700_000_000;
    if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        now_secs = d.as_secs() as i64;
    }
    t1.last_played_at = Some(now_secs - 120);
    t77.last_played_at = Some(now_secs - 10);

    track_repo.upsert(&t1).unwrap();
    track_repo.upsert(&t77).unwrap();
    history_repo.record_play(&t1.id, 30.0, false, true).unwrap();
    history_repo
        .record_play(&t77.id, 30.0, false, true)
        .unwrap();

    let mut state = LibraryState {
        all_tracks: vec![t1.clone(), t77.clone()],
        ..Default::default()
    };

    // Global sort is Artist Ascending ("Artist A" before "Artist Z"),
    // yet Recently Played must put the most recently played track ("Zebra") first.
    state.update_displayed_tracks(
        &history_repo,
        &playlist_repo,
        &smart_repo,
        &album_repo,
        &artist_repo,
        &genre_repo,
        &track_repo,
        crate::components::sidebar::NavItem::RecentlyPlayed,
        "",
        SortField::Artist,
        SortOrder::Ascending,
    );
    assert_eq!(titles(&state.displayed_tracks), ["Zebra", "Alpha"]);

    // Changing the global sort order must not reorder Recently Played either.
    state.update_displayed_tracks(
        &history_repo,
        &playlist_repo,
        &smart_repo,
        &album_repo,
        &artist_repo,
        &genre_repo,
        &track_repo,
        crate::components::sidebar::NavItem::RecentlyPlayed,
        "",
        SortField::Title,
        SortOrder::Ascending,
    );
    assert_eq!(titles(&state.displayed_tracks), ["Zebra", "Alpha"]);
}
