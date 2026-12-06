//! Block-level parsing: headings, paragraphs, quotes, lists, fences, rules.

use super::{parse_inline, Block, Inline};

/// Parse Markdown into display blocks.
pub fn parse(input: &str) -> Vec<Block> {
    let normalised = input.replace("\r\n", "\n").replace('\r', "\n");
    parse_lines(&normalised)
}

fn parse_lines(input: &str) -> Vec<Block> {
    let lines: Vec<&str> = input.split('\n').collect();
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            index += 1;
            continue;
        }

        if let Some((fence, language)) = fence_start(trimmed) {
            let mut code = Vec::new();
            index += 1;
            while index < lines.len() {
                let candidate = lines[index].trim();
                if is_closing_fence(candidate, fence) {
                    index += 1;
                    break;
                }
                code.push(lines[index]);
                index += 1;
            }
            blocks.push(Block::Code {
                language,
                text: code.join("\n"),
            });
            continue;
        }

        if let Some((level, text)) = heading(trimmed) {
            blocks.push(Block::Heading {
                level,
                content: parse_inline(text),
            });
            index += 1;
            continue;
        }

        if is_rule(trimmed) {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }

        if trimmed.starts_with('>') {
            let mut quoted = Vec::new();
            while index < lines.len() {
                let candidate = lines[index].trim_start();
                let Some(rest) = candidate.strip_prefix('>') else {
                    break;
                };
                quoted.push(rest.strip_prefix(' ').unwrap_or(rest));
                index += 1;
            }
            blocks.push(Block::Quote {
                blocks: parse_lines(&quoted.join("\n")),
            });
            continue;
        }

        if list_marker(trimmed).is_some() {
            let (block, next) = parse_list(&lines, index);
            blocks.push(block);
            index = next;
            continue;
        }

        // A paragraph: consecutive ordinary lines. Two trailing spaces or a
        // trailing backslash make a hard break; otherwise lines join with a
        // space so wrapped source stays one sentence.
        let mut text = String::new();
        while index < lines.len() {
            let candidate = lines[index];
            let candidate_trimmed = candidate.trim();
            if candidate_trimmed.is_empty()
                || fence_start(candidate_trimmed).is_some()
                || heading(candidate_trimmed).is_some()
                || is_rule(candidate_trimmed)
                || candidate_trimmed.starts_with('>')
                || list_marker(candidate_trimmed).is_some()
            {
                break;
            }
            let hard_break = candidate.ends_with("  ") || candidate.ends_with('\\');
            let piece = if hard_break {
                candidate.trim_end_matches('\\').trim_end()
            } else {
                candidate_trimmed
            };
            if !text.is_empty() {
                text.push(if hard_break { '\n' } else { ' ' });
            }
            text.push_str(piece);
            index += 1;
        }
        if !text.is_empty() {
            blocks.push(Block::Paragraph {
                content: parse_inline(&text),
            });
        } else {
            // Defensive: always make progress even if a line looked special to
            // one predicate and ordinary to another.
            index += 1;
        }
    }
    blocks
}

fn parse_list(lines: &[&str], mut index: usize) -> (Block, usize) {
    let first = lines[index].trim();
    let (ordered, mut start) = match list_marker(first).expect("caller checked the marker") {
        ListMarker::Ordered(number) => (true, number),
        ListMarker::Bullet => (false, 1),
    };
    let mut items: Vec<Vec<Inline>> = Vec::new();
    let mut current = String::new();

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            // One blank line may separate items of the same kind. A switch
            // from bullets to numbers (or the reverse) starts a new list.
            let continues = index + 1 < lines.len()
                && matches!(
                    (ordered, list_marker(lines[index + 1].trim())),
                    (false, Some(ListMarker::Bullet)) | (true, Some(ListMarker::Ordered(_)))
                );
            if continues {
                index += 1;
                continue;
            }
            break;
        }
        let marker = list_marker(trimmed);
        let indented = line.starts_with("  ") || line.starts_with('\t');
        match marker {
            Some(ListMarker::Bullet) if !indented => {
                if !current.is_empty() {
                    items.push(parse_inline(current.trim()));
                }
                current = trimmed
                    .trim_start_matches(['-', '*', '+'])
                    .trim_start()
                    .to_string();
                index += 1;
            }
            Some(ListMarker::Ordered(number)) if !indented => {
                if !current.is_empty() {
                    items.push(parse_inline(current.trim()));
                }
                if items.is_empty() {
                    start = number;
                }
                current = trimmed
                    .split_once('.')
                    .map(|(_, rest)| rest.trim_start())
                    .unwrap_or("")
                    .to_string();
                index += 1;
            }
            _ if indented => {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(trimmed);
                index += 1;
            }
            _ => break,
        }
    }
    if !current.is_empty() {
        items.push(parse_inline(current.trim()));
    }
    (
        Block::List {
            ordered,
            start,
            items,
        },
        index,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListMarker {
    Bullet,
    Ordered(u64),
}

fn list_marker(line: &str) -> Option<ListMarker> {
    let first = line.chars().next()?;
    if matches!(first, '-' | '*' | '+') {
        let rest = line[1..].strip_prefix(' ')?;
        return (!rest.is_empty()).then_some(ListMarker::Bullet);
    }
    let digit_count = line.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digit_count == 0 || digit_count > 9 {
        return None;
    }
    let (number, rest) = line.split_at(digit_count);
    let rest = rest.strip_prefix('.')?.strip_prefix(' ')?;
    (!rest.is_empty()).then(|| ListMarker::Ordered(number.parse().unwrap_or(1)))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.chars().take_while(|ch| *ch == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if rest.is_empty() {
        return Some((level as u8, ""));
    }
    let text = rest.strip_prefix(' ')?;
    // ATX closing hashes are decoration, not content.
    let text = text.trim_end();
    let text = text.trim_end_matches('#').trim_end();
    Some((level as u8, text))
}

fn fence_start(line: &str) -> Option<(&str, Option<String>)> {
    let trimmed = line.trim_start();
    let marker = trimmed
        .starts_with("```")
        .then_some("```")
        .or_else(|| trimmed.starts_with("~~~").then_some("~~~"))?;
    let info = trimmed[marker.len()..].trim();
    let language = info
        .split_whitespace()
        .next()
        .filter(|language| !language.is_empty())
        .map(|language| language.to_string());
    Some((marker, language))
}

fn is_closing_fence(line: &str, marker: &str) -> bool {
    line.starts_with(marker)
        && line
            .trim_matches(marker.chars().next().unwrap_or('`'))
            .trim()
            .is_empty()
}

fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|ch| ch == '-')
            || compact.chars().all(|ch| ch == '*')
            || compact.chars().all(|ch| ch == '_'))
}
