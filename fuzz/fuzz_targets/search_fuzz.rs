#![no_main]

//! Fuzz the query parser and ranker.
//!
//! The index is empty on purpose: the interesting input is the query string,
//! which the user types freely and which drives field syntax, wildcards and
//! ranking. An empty index still exercises every parsing path, and keeps the
//! target independent of the library fixture.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(query) = std::str::from_utf8(data) else {
        return;
    };
    let index = search::SearchIndex::default();
    let _ = index.search(query, &[], 20);
});
