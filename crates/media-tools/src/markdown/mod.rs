//! A small, dependency-free Markdown reader for album liner notes.
//!
//! Liner notes are user prose, not a web page. This parser therefore covers the
//! subset that belongs in notes — headings, paragraphs, emphasis, inline code,
//! links, quotes, lists, fenced code and rules — and deliberately produces
//! structured blocks instead of HTML. The UI paints those blocks with its own
//! fonts, and [`plain_text`] gives screen readers and search a flat form.
//!
//! Façade: block/inline parsing and text flattening live in submodules.
//!
//! Raw HTML is never interpreted. A link is only kept when it uses `http`,
//! `https` or `mailto`; anything else stays visible as ordinary text, so a
//! `javascript:` payload in a shared notes file cannot become a button.

use serde::{Deserialize, Serialize};

/// Notes larger than this are refused. It is roomy for an essay (about 250
/// pages of plain text) while keeping an accidental paste from stalling the UI.
pub const MAX_NOTE_BYTES: usize = 256 * 1024;

/// A span of inline text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Inline {
    Text { text: String },
    Emphasis { text: String },
    Strong { text: String },
    Code { text: String },
    Link { text: String, url: String },
}

impl Inline {
    pub(super) fn text(&self) -> &str {
        match self {
            Self::Text { text }
            | Self::Emphasis { text }
            | Self::Strong { text }
            | Self::Code { text }
            | Self::Link { text, .. } => text,
        }
    }
}

/// A block of liner notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph {
        content: Vec<Inline>,
    },
    Quote {
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Inline>>,
    },
    Code {
        language: Option<String>,
        text: String,
    },
    Rule,
}

/// Reject notes that are too large or contain a NUL byte. Both are storage
/// problems, not formatting ones, so they are checked before the editor saves.
pub fn validate_notes(notes: &str) -> Result<(), crate::MediaError> {
    if notes.len() > MAX_NOTE_BYTES {
        return Err(crate::MediaError::InvalidInput(format!(
            "liner notes are {} bytes; the limit is {MAX_NOTE_BYTES}",
            notes.len()
        )));
    }
    if notes.contains('\0') {
        return Err(crate::MediaError::InvalidInput(
            "liner notes contain a NUL byte".to_string(),
        ));
    }
    Ok(())
}

mod blocks;
mod inline;
mod text;

pub use blocks::parse;
pub use inline::{parse_inline, safe_link};
pub use text::{flatten_inline, plain_text, summary};

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph_text(block: &Block) -> String {
        match block {
            Block::Paragraph { content } => flatten_inline(content),
            other => panic!("expected a paragraph, got {other:?}"),
        }
    }

    #[test]
    fn headings_and_paragraphs_keep_their_structure() {
        let blocks = parse("# Side One\n\nA warm, close recording.\n\n### Notes");
        assert_eq!(blocks.len(), 3);
        assert!(matches!(
            &blocks[0],
            Block::Heading { level: 1, content } if flatten_inline(content) == "Side One"
        ));
        assert_eq!(paragraph_text(&blocks[1]), "A warm, close recording.");
        assert!(matches!(&blocks[2], Block::Heading { level: 3, .. }));
    }

    #[test]
    fn emphasis_strong_code_and_links_are_structured() {
        let blocks = parse(
            "This is *quiet*, **loud**, `44.1 kHz`, and [the source](https://example.com/notes).",
        );
        let content = match &blocks[0] {
            Block::Paragraph { content } => content,
            other => panic!("expected paragraph, got {other:?}"),
        };
        assert!(content
            .iter()
            .any(|item| matches!(item, Inline::Emphasis { text } if text == "quiet")));
        assert!(content
            .iter()
            .any(|item| matches!(item, Inline::Strong { text } if text == "loud")));
        assert!(content
            .iter()
            .any(|item| matches!(item, Inline::Code { text } if text == "44.1 kHz")));
        assert!(content.iter().any(|item| matches!(
            item,
            Inline::Link { text, url } if text == "the source" && url == "https://example.com/notes"
        )));
    }

    #[test]
    fn unsafe_links_never_become_links() {
        let blocks = parse("[click](javascript:alert(1)) and <file:///etc/passwd>");
        let blocks_text = blocks
            .iter()
            .map(|block| match block {
                Block::Paragraph { content } => flatten_inline(content),
                _ => String::new(),
            })
            .collect::<String>();
        assert!(blocks_text.contains("javascript:alert(1)"));
        assert!(blocks_text.contains("file:///etc/passwd"));
        assert!(!blocks.iter().any(|block| match block {
            Block::Paragraph { content } => content
                .iter()
                .any(|inline| matches!(inline, Inline::Link { .. })),
            _ => false,
        }));
    }

    #[test]
    fn lists_quotes_and_rules_parse() {
        let blocks = parse("- one\n- two\n\n1. first\n2. second\n\n> A quote\n\n---");
        assert!(matches!(
            &blocks[0],
            Block::List { ordered: false, items, .. } if items.len() == 2
        ));
        assert!(matches!(
            &blocks[1],
            Block::List { ordered: true, start: 1, items, .. } if items.len() == 2
        ));
        assert!(matches!(&blocks[2], Block::Quote { blocks } if !blocks.is_empty()));
        assert!(matches!(&blocks[3], Block::Rule));
    }

    #[test]
    fn fenced_code_is_not_formatted_as_prose() {
        let blocks = parse("```rust\nlet x = **not bold**;\n```\n");
        match &blocks[0] {
            Block::Code { language, text } => {
                assert_eq!(language.as_deref(), Some("rust"));
                assert_eq!(text, "let x = **not bold**;");
            }
            other => panic!("expected code, got {other:?}"),
        }
    }

    #[test]
    fn escapes_and_unclosed_markers_stay_visible() {
        let blocks = parse(r"5 \* 3 and a lone * marker");
        let text = paragraph_text(&blocks[0]);
        assert!(text.contains("5 * 3"));
        assert!(text.contains("lone * marker"));
    }

    #[test]
    fn plain_text_is_readable_and_has_no_markup() {
        let text = plain_text("# Title\n\nA **bold** claim.\n\n- one\n- two");
        assert_eq!(text, "Title\nA bold claim.\n• one\n• two");
    }

    #[test]
    fn summary_is_bounded_on_character_boundaries() {
        assert_eq!(
            summary("# Hello\n\nA useful note.", 100),
            "Hello A useful note."
        );
        let shortened = summary("αααααααααα", 5);
        assert_eq!(shortened, "αααα…");
    }

    #[test]
    fn oversized_notes_are_refused() {
        let huge = "x".repeat(MAX_NOTE_BYTES + 1);
        assert!(validate_notes(&huge).is_err());
        assert!(validate_notes("a\0b").is_err());
        validate_notes("ordinary notes").unwrap();
    }
}
