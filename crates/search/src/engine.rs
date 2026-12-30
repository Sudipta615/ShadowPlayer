use std::collections::BTreeSet;

use domain::models::{Playlist, Track};
use domain::text::fold_search_key;

/// Bitmask of ASCII letters present in a lowercased string: bit (c - 'a') is
/// set when the string contains that letter. Used to make single-letter
/// queries O(1) per track.
fn ascii_mask(s: &str) -> u32 {
    let mut mask = 0u32;
    for b in s.bytes() {
        if b.is_ascii_lowercase() {
            mask |= 1u32 << (b - b'a');
        }
    }
    mask
}

// A substring can only occur if all its adjacent byte pairs occur.
// Collisions merely admit more candidates for exact matching. Using
// bytes also works on folded UTF-8, including non-Latin scripts.
fn pair_mask(text: &str) -> u64 {
    text.as_bytes().windows(2).fold(0, |mask, pair| {
        let hash = u32::from(pair[0]) * 31 + u32::from(pair[1]);
        mask | (1u64 << (hash & 63))
    })
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    letters: u32,
}

impl Token {
    fn matches(&self, field: &str, mask: u32) -> bool {
        if mask & self.letters != self.letters {
            return false;
        }
        (self.text.len() == 1 && self.letters != 0) || field.contains(&self.text)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchResult {
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub artists: Vec<String>,
    pub albums: Vec<String>,
}

impl SearchResult {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.playlists.is_empty()
            && self.artists.is_empty()
            && self.albums.is_empty()
    }
}

/// In-memory search over the library. No database access (AGENTS.md §1).
#[derive(Debug, Clone, Default)]
pub struct SearchEngine;

impl SearchEngine {
    pub fn new() -> Self {
        Self
    }

    /// Convenience one-shot search. This rebuilds the whole index per
    /// call (cloning every track), so anything searching per keystroke
    /// must use [`SearchIndex`] instead — the app keeps one and rebuilds
    /// it only when the library changes.
    pub fn search(
        &self,
        query: &str,
        tracks: &[Track],
        playlists: &[Playlist],
        limit: usize,
    ) -> SearchResult {
        SearchIndex::build(tracks).search(query, playlists, limit)
    }
}

/// A library pre-lowercased once, so a per-keystroke search never allocates
/// or re-folds a tag. `LibraryState` keeps one of these and rebuilds it only
/// when the library changes.
#[derive(Debug, Clone, Default)]
pub struct SearchIndex {
    entries: Vec<IndexedTrack>,
    // Keep the first pass contiguous so misses need no tag or Track loads.
    pairs: Vec<u64>,
    /// (display name, folded key, ascii mask) per distinct artist/album,
    /// folded once at build so a search never re-lowers per keystroke.
    distinct_artists: Vec<(String, String, u32)>,
    distinct_albums: Vec<(String, String, u32)>,
}

#[derive(Debug, Clone)]
struct IndexedTrack {
    track: Track,
    title: String,
    title_mask: u32,
    word_starts: u32,
    artist: String,
    artist_mask: u32,
    album: String,
    album_mask: u32,
    genre: String,
    genre_mask: u32,
    path: String,
    path_mask: u32,
    year: String,
    haystack: String,
    haystack_mask: u32,
}

/// A search field a `field:value` term can be scoped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Artist,
    Album,
    Genre,
    Folder,
    Year,
}

impl Field {
    fn parse(prefix: &str) -> Option<Self> {
        match prefix.to_ascii_lowercase().as_str() {
            "title" | "t" => Some(Self::Title),
            "artist" | "a" => Some(Self::Artist),
            "album" => Some(Self::Album),
            "genre" | "g" => Some(Self::Genre),
            "folder" | "path" => Some(Self::Folder),
            "year" | "y" => Some(Self::Year),
            _ => None,
        }
    }

    fn value<'a>(&self, entry: &'a IndexedTrack) -> (&'a str, u32) {
        match self {
            Self::Title => (&entry.title, entry.title_mask),
            Self::Artist => (&entry.artist, entry.artist_mask),
            Self::Album => (&entry.album, entry.album_mask),
            Self::Genre => (&entry.genre, entry.genre_mask),
            Self::Folder => (&entry.path, entry.path_mask),
            // Year is digits; the ascii mask fast path is meaningless but
            // harmless (tokens are checked as substrings regardless).
            Self::Year => (&entry.year, 0),
        }
    }
}

/// One parsed query term: an optional field scope and its folded tokens.
#[derive(Debug, Clone)]
struct QueryTerm {
    field: Option<Field>,
    tokens: Vec<Token>,
}

fn fold_tokens(text: &str) -> Vec<Token> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(fold_search_key)
        .filter(|t| !t.is_empty())
        .map(|text| Token {
            letters: ascii_mask(&text),
            text,
        })
        .collect()
}

/// Parse a query into terms.
///
/// Whitespace separates terms. A term of the form `field:value` (with a
/// known field prefix: `title:`, `artist:`, `album:`, `genre:`,
/// `folder:`/`path:`, `year:`) is scoped to that field; anything else —
/// including colons that are not a field, like `12:30` — is a generic
/// term matched against the whole track. Every token is diacritic-folded
/// to match the folded index keys.
fn parse_query(query: &str) -> Vec<QueryTerm> {
    let mut terms = Vec::new();
    for raw in query.split_whitespace() {
        let (field, text) = match raw.split_once(':') {
            Some((prefix, rest)) if !rest.is_empty() => match Field::parse(prefix) {
                Some(field) => (Some(field), rest),
                None => (None, raw),
            },
            _ => (None, raw),
        };
        let tokens = fold_tokens(text);
        if !tokens.is_empty() {
            terms.push(QueryTerm { field, tokens });
        }
    }
    terms
}

impl SearchIndex {
    pub fn build(tracks: &[Track]) -> Self {
        let mut pairs = Vec::with_capacity(tracks.len());
        let entries = tracks
            .iter()
            .map(|track| {
                let title = fold_search_key(&track.title);
                let artist = fold_search_key(&track.artist);
                let album = fold_search_key(&track.album);
                let genre = fold_search_key(track.genre.as_deref().unwrap_or(""));
                let path = fold_search_key(&track.path.to_string_lossy());
                let year = track.year.map(|y| y.to_string()).unwrap_or_default();
                // Combined haystack used for the cheap "does this track match
                // at all" test; one contains per term instead of five.
                let haystack = format!("{title} {artist} {album} {genre} {path}");
                pairs.push(pair_mask(&haystack));
                let word_starts = title
                    .split(' ')
                    .filter_map(|word| word.as_bytes().first())
                    .filter(|b| b.is_ascii_lowercase())
                    .fold(0, |mask, b| mask | (1 << (b - b'a')));
                IndexedTrack {
                    word_starts,
                    title_mask: ascii_mask(&title),
                    artist_mask: ascii_mask(&artist),
                    album_mask: ascii_mask(&album),
                    genre_mask: ascii_mask(&genre),
                    path_mask: ascii_mask(&path),
                    haystack_mask: ascii_mask(&haystack),
                    title,
                    artist,
                    album,
                    genre,
                    path,
                    year,
                    haystack,
                    track: track.clone(),
                }
            })
            .collect();
        // Unique artist/album names (folded once here), so side lists are
        // matched over the distinct set instead of once per track.
        let fold_distinct = |names: &BTreeSet<String>| {
            names
                .iter()
                .map(|name| {
                    let folded = fold_search_key(name);
                    let mask = ascii_mask(&folded);
                    (name.clone(), folded, mask)
                })
                .collect::<Vec<_>>()
        };
        let mut artists: BTreeSet<String> = BTreeSet::new();
        let mut albums: BTreeSet<String> = BTreeSet::new();
        for track in tracks {
            if !track.artist.is_empty() {
                artists.insert(track.artist.clone());
            }
            if !track.album.is_empty() {
                albums.insert(track.album.clone());
            }
        }
        Self {
            entries,
            pairs,
            distinct_artists: fold_distinct(&artists),
            distinct_albums: fold_distinct(&albums),
        }
    }

    pub fn search(&self, query: &str, playlists: &[Playlist], limit: usize) -> SearchResult {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return SearchResult::default();
        }

        // Tokenise like the FTS query this replaces: whitespace-separated
        // terms, each term's alphanumeric runs folded and ANDed. A term
        // with no alphanumeric run is dropped; if nothing survives, return
        // nothing. `field:value` terms are scoped (see `parse_query`).
        let terms = parse_query(trimmed);
        if terms.is_empty() {
            return SearchResult::default();
        }
        // term_in checks that every token of a term appears (in order, as
        // substrings) in the field. The haystacks are already folded.
        // Single ASCII letters are tested against a precomputed bitmask,
        // which is much cheaper than a substring search.
        let term_in = |field: &str, mask: u32, tokens: &[Token]| -> bool {
            tokens.iter().all(|token| token.matches(field, mask))
        };

        // Score matched tracks instead of returning library order: a
        // title hit outranks an artist hit, which outranks an album,
        // genre, or path-only hit, and a hit at the *start* of the title
        // (where people actually look) outranks a mid-title substring.
        // Ties keep library order.
        // Scores are small integers (max 30+40+15+8+4), so matches are
        // bucketed by score instead of collected and sorted: a query
        // that matches the whole 100k library must stay a linear scan
        // with a handful of allocations, which the per-keystroke budget
        // test enforces. Each bucket keeps only its first `limit`
        // entries (library order) — the global top-`limit` can include
        // at most `limit` from any one bucket, so nothing past the cap
        // can ever be emitted.
        const MAX_SCORE: usize = 97;
        let mut buckets: [Vec<usize>; MAX_SCORE + 1] = std::array::from_fn(|_| Vec::new());
        // Hoisted out of the per-track loop: collecting this per entry
        // allocated once per matched track, which dominated the scan
        // cost when a query matched the whole library.
        let generic_tokens: Vec<&Token> = terms
            .iter()
            .filter(|t| t.field.is_none())
            .flat_map(|t| t.tokens.iter())
            .collect();
        let has_title_terms = terms
            .iter()
            .any(|t| matches!(t.field, None | Some(Field::Title)));
        let title_term = |term: &QueryTerm| matches!(term.field, None | Some(Field::Title));
        // Year is deliberately excluded from the combined haystack.
        let required = terms
            .iter()
            .filter(|term| term.field != Some(Field::Year))
            .flat_map(|term| &term.tokens)
            .fold(0, |bits, token| bits | pair_mask(&token.text));
        for (idx, &pairs) in self.pairs.iter().enumerate() {
            if pairs & required != required {
                continue;
            }
            let entry = &self.entries[idx];
            let matched = terms.iter().all(|term| match term.field {
                None => term_in(&entry.haystack, entry.haystack_mask, &term.tokens),
                Some(field) => {
                    let (value, mask) = field.value(entry);
                    term_in(value, mask, &term.tokens)
                }
            });
            if !matched {
                continue;
            }

            let mut score: u32 = 0;
            // One pass over the title-applicable tokens: presence (for
            // the all-in-title bonus) and word-start position (occurrence
            // at 0 or right after a space) come from the same finds, so
            // scoring a whole-library match costs no extra scans.
            let mut title_all = has_title_terms;
            let mut word_start = false;
            for term in terms.iter().filter(|t| title_term(t)) {
                for token in &term.tokens {
                    if entry.title_mask & token.letters != token.letters {
                        title_all = false;
                        continue;
                    }
                    if token.text.len() == 1 && token.letters != 0 {
                        word_start |=
                            term.field.is_none() && entry.word_starts & token.letters != 0;
                        continue;
                    }
                    let mut found = false;
                    // Match offsets stay on UTF-8 boundaries, including
                    // when a title contains repeated multibyte characters.
                    for (pos, _) in entry.title.match_indices(token.text.as_str()) {
                        found = true;
                        if term.field.is_none()
                            && (pos == 0 || entry.title.as_bytes()[pos - 1] == b' ')
                        {
                            word_start = true;
                            break;
                        }
                    }
                    if !found {
                        title_all = false;
                    }
                }
            }
            if title_all {
                score += 30;
            }
            if word_start {
                score += 40;
            }
            if generic_tokens
                .iter()
                .any(|token| token.matches(&entry.artist, entry.artist_mask))
            {
                score += 15;
            }
            if generic_tokens
                .iter()
                .any(|token| token.matches(&entry.album, entry.album_mask))
            {
                score += 8;
            }
            if generic_tokens
                .iter()
                .any(|token| token.matches(&entry.genre, entry.genre_mask))
            {
                score += 4;
            }
            // No path bonus: scanning the (long) path string per match
            // bought no ranking anyone could see, and the budget test
            // showed it in the per-keystroke cost.
            let bucket = &mut buckets[score as usize];
            if bucket.len() < limit {
                bucket.push(idx);
            }
        }
        let mut matched_tracks: Vec<Track> = Vec::with_capacity(limit);
        for bucket in buckets.iter().rev() {
            for &idx in bucket {
                if matched_tracks.len() >= limit {
                    break;
                }
                matched_tracks.push(self.entries[idx].track.clone());
            }
            if matched_tracks.len() >= limit {
                break;
            }
        }

        // Side lists matched over the pre-folded distinct names. A list
        // answers to generic terms plus terms scoped to its own field.
        let side_filter = |distinct: &[(String, String, u32)], field: Field| -> Vec<String> {
            let applicable: Vec<&QueryTerm> = terms
                .iter()
                .filter(|t| t.field.is_none() || t.field == Some(field))
                .collect();
            if applicable.is_empty() {
                return Vec::new();
            }
            distinct
                .iter()
                .filter(|(_, folded, mask)| {
                    applicable
                        .iter()
                        .all(|term| term_in(folded, *mask, &term.tokens))
                })
                .take(limit)
                .map(|(name, _, _)| name.clone())
                .collect()
        };
        let matched_artists = side_filter(&self.distinct_artists, Field::Artist);
        let matched_albums = side_filter(&self.distinct_albums, Field::Album);

        // Playlists match on generic (and title-scoped) terms, folded.
        let matched_playlists: Vec<Playlist> = playlists
            .iter()
            .filter(|p| {
                let name = fold_search_key(&p.name);
                terms
                    .iter()
                    .filter(|t| matches!(t.field, None | Some(Field::Title)))
                    .all(|term| {
                        term.tokens
                            .iter()
                            .all(|token| name.contains(token.text.as_str()))
                    })
            })
            .take(limit)
            .cloned()
            .collect();

        SearchResult {
            tracks: matched_tracks,
            playlists: matched_playlists,
            artists: matched_artists,
            albums: matched_albums,
        }
    }
}
