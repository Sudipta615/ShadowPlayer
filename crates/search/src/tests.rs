#[cfg(test)]
mod unit {
    use crate::SearchEngine;
    use domain::ids::TrackId;
    use domain::models::{Playlist, Track};
    use std::path::PathBuf;

    fn track(path: &str, title: &str, artist: &str, album: &str) -> Track {
        Track {
            id: TrackId::new(),
            path: PathBuf::from(path),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            genre: None,
            year: Some(2024),
            track_number: Some(1),
            disc_number: Some(1),
            duration_secs: 180.0,
            bpm: None,
            sample_rate: 44100,
            channels: 2,
            format: "FLAC".to_string(),
            bitrate_kbps: Some(900),
            bit_depth: Some(16),
            is_lossless: true,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: 1_000,
            mtime_unix_secs: 1_700_000_000,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: 1_700_000_000,
        }
    }

    fn playlist(name: &str) -> Playlist {
        Playlist {
            id: domain::ids::PlaylistId::new(),
            name: name.to_string(),
            description: None,
            track_count: 0,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn unicode_title_matches_keep_character_boundaries() {
        let tracks = [track("/music/song.flac", "আমার গান 東京", "Artist", "Album")];
        let engine = SearchEngine::new();
        for query in ["আ", "গান", "東", "title:東京"] {
            let result = engine.search(query, &tracks, &[], 10);
            assert_eq!(result.tracks.len(), 1, "query {query}");
        }
    }

    #[test]
    fn an_artist_past_the_track_limit_still_appears() {
        let tracks: Vec<Track> = (0..5)
            .map(|i| {
                track(
                    &format!("/music/deep/{i}.flac"),
                    &format!("Filler {i}"),
                    "Obscure Collective",
                    "Deep Cuts",
                )
            })
            .collect();

        let engine = SearchEngine::new();
        let result = engine.search("Obscure", &tracks, &[], 1);

        assert_eq!(result.tracks.len(), 1, "the track list is truncated");
        assert_eq!(
            result.artists,
            vec!["Obscure Collective".to_string()],
            "but the artist is found by its own query"
        );
    }

    #[test]
    fn albums_are_found_and_deduplicated() {
        let mut tracks = Vec::new();
        for (i, artist) in ["First Artist", "Second Artist"].iter().enumerate() {
            for j in 0..(i + 1) {
                tracks.push(track(
                    &format!("/music/same/{artist}/{j}.flac"),
                    &format!("Song {j}"),
                    artist,
                    "Shared Name",
                ));
            }
        }

        let engine = SearchEngine::new();
        let result = engine.search("Shared", &tracks, &[], 10);
        assert_eq!(result.albums, vec!["Shared Name".to_string()]);
    }

    #[test]
    fn playlists_are_found_by_name() {
        let playlists = vec![playlist("Road Trip"), playlist("Focus")];

        let engine = SearchEngine::new();
        let result = engine.search("road", &[], &playlists, 10);
        assert_eq!(result.playlists.len(), 1);
        assert_eq!(result.playlists[0].name, "Road Trip");
    }

    #[test]
    fn a_query_without_tokens_returns_nothing() {
        let tracks = vec![track("/music/a.flac", "Anything", "Someone", "Somewhere")];

        let engine = SearchEngine::new();
        let result = engine.search("!!!", &tracks, &[], 10);
        assert!(result.is_empty());
    }

    /// Terms may match different fields, as they did in one FTS row: the
    /// artist and the album need not be the same column.
    #[test]
    fn a_query_may_span_several_fields() {
        let tracks = vec![track(
            "/music/miles.flac",
            "So What",
            "Miles Davis",
            "Kind of Blue",
        )];

        let engine = SearchEngine::new();
        let result = engine.search("miles kind", &tracks, &[], 10);
        assert_eq!(result.tracks.len(), 1);
        assert_eq!(result.tracks[0].title, "So What");
    }

    /// The file path was part of the indexed row, so a folder name is a hit.
    #[test]
    fn tracks_are_found_by_path() {
        let tracks = vec![track(
            "/music/Live at Leeds/01.flac",
            "Untitled",
            "Someone",
            "Somewhere",
        )];

        let engine = SearchEngine::new();
        let result = engine.search("leeds", &tracks, &[], 10);
        assert_eq!(result.tracks.len(), 1);
    }

    /// Artist and album results are capped like the per-repository queries
    /// they replaced, so a broad query cannot return the whole library.
    #[test]
    fn artist_and_album_lists_are_bounded_by_the_limit() {
        let tracks: Vec<Track> = (0..5)
            .map(|i| {
                track(
                    &format!("/music/{i}.flac"),
                    "Same Title",
                    &format!("Artist {i}"),
                    &format!("Album {i}"),
                )
            })
            .collect();

        let engine = SearchEngine::new();
        let result = engine.search("Artist", &tracks, &[], 2);
        assert_eq!(
            result.artists,
            vec!["Artist 0".to_string(), "Artist 1".to_string()]
        );
        assert_eq!(result.tracks.len(), 2);
    }

    /// Accented names are found by unaccented queries (and vice versa):
    /// both sides are diacritic-folded.
    #[test]
    fn diacritics_fold_on_both_sides() {
        let tracks = vec![
            track(
                "/music/1.flac",
                "Crazy in Love",
                "Beyoncé",
                "Dangerously in Love",
            ),
            track("/music/2.flac", "Jóga", "Björk", "Homogenic"),
            track("/music/3.flac", "Plain", "Plain Artist", "Plain Album"),
        ];
        let engine = SearchEngine::new();

        let r = engine.search("beyonce", &tracks, &[], 10);
        assert_eq!(r.tracks.len(), 1);
        assert_eq!(r.artists, vec!["Beyoncé".to_string()]);

        let r = engine.search("bjork", &tracks, &[], 10);
        assert_eq!(r.artists, vec!["Björk".to_string()]);

        // Accented query against an unaccented name folds the other way.
        let r = engine.search("pläin", &tracks, &[], 10);
        assert!(!r.tracks.is_empty(), "accented query still matches");
    }

    /// `field:value` scopes a term; an unknown prefix stays generic text.
    #[test]
    fn field_syntax_scopes_terms() {
        let tracks = vec![
            track(
                "/music/1.flac",
                "Blue in Green",
                "Miles Davis",
                "Kind of Blue",
            ),
            track(
                "/music/2.flac",
                "Blue Suede Shoes",
                "Elvis Presley",
                "Elvis",
            ),
        ];
        let engine = SearchEngine::new();

        let r = engine.search("artist:presley", &tracks, &[], 10);
        assert_eq!(r.tracks.len(), 1);
        assert_eq!(r.tracks[0].title, "Blue Suede Shoes");

        let r = engine.search("artist:miles blue", &tracks, &[], 10);
        assert_eq!(r.tracks.len(), 1);
        assert_eq!(r.tracks[0].title, "Blue in Green");

        // The scoped-out field must not leak: no Elvis track is by Miles.
        let r = engine.search("artist:miles suede", &tracks, &[], 10);
        assert!(r.tracks.is_empty());

        let r = engine.search("year:2024", &tracks, &[], 10);
        assert_eq!(r.tracks.len(), 2);
        let r = engine.search("year:1999", &tracks, &[], 10);
        assert!(r.tracks.is_empty());

        // A colon that is not a field prefix is ordinary generic text.
        let r = engine.search("12:30", &tracks, &[], 10);
        assert!(r.tracks.is_empty(), "no crash, no bogus field: {r:?}");
    }

    /// Title hits outrank artist hits, which outrank album hits —
    /// regardless of library order.
    #[test]
    fn results_are_ranked_title_first() {
        let tracks = vec![
            track("/music/1.flac", "Filler One", "Moonlighters", "Other"),
            track("/music/2.flac", "Filler Two", "Other Artist", "Moon"),
            track("/music/3.flac", "Moonlight Sonata", "Beethoven", "Sonatas"),
        ];
        let engine = SearchEngine::new();
        let r = engine.search("moon", &tracks, &[], 10);
        assert_eq!(r.tracks.len(), 3);
        assert_eq!(r.tracks[0].title, "Moonlight Sonata", "title hit first");
        assert_eq!(r.tracks[1].artist, "Moonlighters", "artist hit second");
        assert_eq!(r.tracks[2].album, "Moon", "album hit third");
    }

    #[test]
    fn wildcards_in_a_query_are_literal() {
        let tracks = vec![
            track("/music/a.flac", "A", "100% Proof", "Covered"),
            track("/music/b.flac", "B", "Plain Artist", "Plain Album"),
        ];

        let engine = SearchEngine::new();
        let result = engine.search("100%", &tracks, &[], 10);
        assert_eq!(result.artists, vec!["100% Proof".to_string()]);
        assert!(
            result.albums.is_empty(),
            "'%' must not match every album: {:?}",
            result.albums
        );
    }

    #[test]
    fn prefilter_keeps_scoped_year_and_unicode_matches_and_rejects_false_positives() {
        let tracks = [
            track("/a", "Tokyo 東京", "Björk", "Elsewhere"),
            track("/b", "ab bc", "Artist", "Other"),
        ];
        let index = crate::SearchIndex::build(&tracks);
        assert_eq!(index.search("year:2024", &[], 10).tracks.len(), 2);
        assert_eq!(
            index
                .search("artist:bjork 東京 year:2024", &[], 10)
                .tracks
                .len(),
            1
        );
        assert!(index.search("abc", &[], 10).tracks.is_empty());
    }

    #[test]
    fn single_letter_ranking_preserves_word_starts_and_library_order() {
        let tracks = [
            track("/1", "Late", "Other", "Other"),
            track("/2", "An apple", "Other", "Other"),
            track("/3", "Été Aube", "Other", "Other"),
        ];
        let result = crate::SearchIndex::build(&tracks).search("a", &[], 2);
        assert_eq!(result.tracks[0].id, tracks[1].id);
        assert_eq!(result.tracks[1].id, tracks[2].id);
    }
}
