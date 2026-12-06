//! Flattening parsed notes to plain text for search, screen readers, and
//! release-note summaries.

use super::{parse, Block, Inline};

pub fn flatten_inline(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        out.push_str(inline.text());
    }
    out
}

/// Flatten the whole document to readable text. Block boundaries become
/// newlines; list items get a bullet or number.
pub fn plain_text(input: &str) -> String {
    let mut out = String::new();
    write_blocks(&parse(input), &mut out);
    out.trim().to_string()
}

fn write_blocks(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Heading { content, .. } | Block::Paragraph { content } => {
                out.push_str(&flatten_inline(content));
                out.push('\n');
            }
            Block::Quote { blocks } => {
                write_blocks(blocks, out);
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                for (index, item) in items.iter().enumerate() {
                    if *ordered {
                        out.push_str(&format!("{}. ", start + index as u64));
                    } else {
                        out.push_str("• ");
                    }
                    out.push_str(&flatten_inline(item));
                    out.push('\n');
                }
            }
            Block::Code { text, .. } => {
                out.push_str(text);
                out.push('\n');
            }
            Block::Rule => {}
        }
    }
}

/// A short preview for a card: the first heading or paragraph, without markup.
pub fn summary(input: &str, max_chars: usize) -> String {
    let flat = plain_text(input);
    let flat = flat.replace('\n', " ");
    let flat = flat.trim();
    if flat.chars().count() <= max_chars {
        return flat.to_string();
    }
    let mut out: String = flat.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
