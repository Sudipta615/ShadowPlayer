pub mod extractor;
pub mod id3_artwork;
pub mod lyrics;

pub use extractor::*;
pub use lyrics::{extract_lyrics, has_lyrics};
