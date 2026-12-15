//! Inline parsing: emphasis, code spans, links, and autolinks.

use super::{flatten_inline, Inline};

pub fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut index = 0;
    let mut text = String::new();

    let flush = |text: &mut String, out: &mut Vec<Inline>| {
        if !text.is_empty() {
            out.push(Inline::Text {
                text: std::mem::take(text),
            });
        }
    };

    while index < bytes.len() {
        // `index` only advances by whole characters, so the slice is never
        // empty here; `break` keeps that invariant panic-free if it changes.
        let Some(ch) = input[index..].chars().next() else {
            break;
        };
        match ch {
            '\\' => {
                index += '\\'.len_utf8();
                if let Some(next) = input[index..].chars().next() {
                    if next.is_ascii_punctuation() {
                        text.push(next);
                        index += next.len_utf8();
                    } else {
                        text.push('\\');
                    }
                } else {
                    text.push('\\');
                }
            }
            '`' => {
                let ticks = count_run(input, index, '`');
                let marker = &input[index..index + ticks];
                if let Some(close) = find_run(input, index + ticks, '`', ticks) {
                    flush(&mut text, &mut out);
                    out.push(Inline::Code {
                        text: input[index + ticks..close].to_string(),
                    });
                    index = close + ticks;
                } else {
                    text.push_str(marker);
                    index += ticks;
                }
            }
            '*' | '_' => {
                let run = count_run(input, index, ch);
                let marker_len = if run >= 2 { 2 } else { 1 };
                let marker = &input[index..index + marker_len];
                if let Some(close) = find_run(input, index + marker_len, ch, marker_len) {
                    let inner = &input[index + marker_len..close];
                    if !inner.is_empty() {
                        flush(&mut text, &mut out);
                        let parsed = parse_inline(inner);
                        out.extend(if marker_len == 2 {
                            merge_strong(parsed)
                        } else {
                            merge_emphasis(parsed)
                        });
                        index = close + marker_len;
                    } else {
                        text.push_str(marker);
                        index += marker_len;
                    }
                } else {
                    text.push_str(marker);
                    index += marker_len;
                }
            }
            '!' if input[index..].starts_with("![") => {
                // Images are not part of liner notes; keep the alt text.
                if let Some((alt, _, end)) = parse_link(input, index + 1) {
                    text.push_str(&alt);
                    index = end;
                } else {
                    text.push('!');
                    index += 1;
                }
            }
            '[' => {
                if let Some((label, url, end)) = parse_link(input, index) {
                    flush(&mut text, &mut out);
                    if safe_link(&url) {
                        out.push(Inline::Link {
                            text: flatten_inline(&parse_inline(&label)),
                            url,
                        });
                    } else {
                        out.push(Inline::Text {
                            text: format!("{} ({})", flatten_inline(&parse_inline(&label)), url),
                        });
                    }
                    index = end;
                } else {
                    text.push('[');
                    index += 1;
                }
            }
            '<' => {
                if let Some((url, end)) = parse_autolink(input, index) {
                    flush(&mut text, &mut out);
                    if safe_link(&url) {
                        let label = url.strip_prefix("mailto:").unwrap_or(&url).to_string();
                        out.push(Inline::Link { text: label, url });
                    } else {
                        out.push(Inline::Text {
                            text: format!("<{url}>"),
                        });
                    }
                    index = end;
                } else {
                    text.push('<');
                    index += 1;
                }
            }
            _ => {
                text.push(ch);
                index += ch.len_utf8();
            }
        }
    }
    flush(&mut text, &mut out);
    merge_adjacent(out)
}

fn merge_strong(parsed: Vec<Inline>) -> Vec<Inline> {
    vec![Inline::Strong {
        text: flatten_inline(&parsed),
    }]
}

fn merge_emphasis(parsed: Vec<Inline>) -> Vec<Inline> {
    vec![Inline::Emphasis {
        text: flatten_inline(&parsed),
    }]
}

fn merge_adjacent(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(inlines.len());
    for inline in inlines {
        if let (Some(Inline::Text { text: previous }), Inline::Text { text }) =
            (out.last_mut(), &inline)
        {
            previous.push_str(text);
        } else {
            out.push(inline);
        }
    }
    out
}

fn parse_link(input: &str, start: usize) -> Option<(String, String, usize)> {
    debug_assert!(input[start..].starts_with('['));
    let close = find_unescaped(input, start + 1, ']')?;
    let mut cursor = close + 1;
    if !input[cursor..].starts_with('(') {
        return None;
    }
    cursor += 1;
    let mut depth = 1;
    let url_start = cursor;
    while cursor < input.len() {
        let ch = input[cursor..].chars().next()?;
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let url = input[url_start..cursor].trim();
                    let url = url
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_matches(['<', '>']);
                    return Some((
                        input[start + 1..close].to_string(),
                        url.to_string(),
                        cursor + 1,
                    ));
                }
            }
            _ => {}
        }
        cursor += ch.len_utf8();
    }
    None
}

fn parse_autolink(input: &str, start: usize) -> Option<(String, usize)> {
    let close = input[start + 1..].find('>')? + start + 1;
    let url = &input[start + 1..close];
    (!url.is_empty() && !url.chars().any(char::is_whitespace)).then(|| (url.to_string(), close + 1))
}

fn find_unescaped(input: &str, start: usize, needle: char) -> Option<usize> {
    let mut escaped = false;
    for (offset, ch) in input[start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == needle {
            return Some(start + offset);
        }
    }
    None
}

fn count_run(input: &str, start: usize, needle: char) -> usize {
    input[start..]
        .chars()
        .take_while(|ch| *ch == needle)
        .map(char::len_utf8)
        .sum()
}

fn find_run(input: &str, start: usize, needle: char, length: usize) -> Option<usize> {
    let mut cursor = start;
    while cursor < input.len() {
        if input[cursor..].starts_with(needle) {
            let run = count_run(input, cursor, needle);
            if run >= length {
                return Some(cursor);
            }
            cursor += run;
        } else {
            cursor += input[cursor..].chars().next()?.len_utf8();
        }
    }
    None
}

/// Only schemes a notes file may turn into a clickable button.
pub fn safe_link(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}
