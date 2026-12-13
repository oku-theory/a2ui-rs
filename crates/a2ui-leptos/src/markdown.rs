//! The inline Markdown subset a Text renders: `**strong**`, `*em*`, `` `code` `` and paragraphs.
//!
//! The parser yields a closed set of nodes, never HTML: a marker without its closing pair is
//! text, and so is everything else, HTML tags, links and images included.

/// How deep strong and emphasis nest before a marker is read as text.
const MAX_DEPTH: usize = 8;

/// One inline run of a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Inline {
    /// Text shown as it is.
    Text(String),
    /// `**…**`: strong importance.
    Strong(Vec<Inline>),
    /// `*…*`: emphasis.
    Em(Vec<Inline>),
    /// `` `…` ``: code, its content never parsed.
    Code(String),
}

/// `text` as paragraphs of inline runs; a line holding only whitespace separates paragraphs.
pub(crate) fn parse(text: &str) -> Vec<Vec<Inline>> {
    let mut paragraphs = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                paragraphs.push(inline(&lines.join("\n"), 0));
                lines.clear();
            }
        } else {
            lines.push(line);
        }
    }
    paragraphs
}

/// The runs of `text`, nested `depth` deep.
fn inline(text: &str, depth: usize) -> Vec<Inline> {
    let mut runs = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let parsed = match first {
            '`' => code(rest),
            '*' if depth < MAX_DEPTH => strong(rest, depth).or_else(|| em(rest, depth)),
            _ => None,
        };
        match parsed {
            Some((run, used)) => {
                if !plain.is_empty() {
                    runs.push(Inline::Text(std::mem::take(&mut plain)));
                }
                runs.push(run);
                rest = &rest[used..];
            }
            None => {
                plain.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        runs.push(Inline::Text(plain));
    }
    runs
}

/// A code span at the start of `text`, and the bytes it takes.
fn code(text: &str) -> Option<(Inline, usize)> {
    let body = text.strip_prefix('`')?;
    let end = body.find('`').filter(|end| *end > 0)?;
    Some((Inline::Code(body[..end].to_owned()), end + 2))
}

/// A strong run at the start of `text`: `**`, its body, then a closing `**`.
fn strong(text: &str, depth: usize) -> Option<(Inline, usize)> {
    let (body, used) = delimited(text, 2)?;
    Some((Inline::Strong(inline(body, depth + 1)), used))
}

/// An emphasis run at the start of `text`: `*`, its body, then a closing `*`.
fn em(text: &str, depth: usize) -> Option<(Inline, usize)> {
    let (body, used) = delimited(text, 1)?;
    Some((Inline::Em(inline(body, depth + 1)), used))
}

/// The body a `marker`-asterisk pair delimits at the start of `text`, and the bytes it takes.
///
/// Asterisks come in runs. The opening run must be followed by a non-space, so `2 * 3 * 4`
/// stays text. A later run preceded by a non-space closes the runs opened since it, innermost
/// first, and what it has left closes this one. Code spans are skipped, never parsed.
fn delimited(text: &str, marker: usize) -> Option<(&str, usize)> {
    let opening = run_length(text);
    if opening < marker || text[opening..].chars().next()?.is_whitespace() {
        return None;
    }
    let mut open: Vec<usize> = Vec::new();
    if opening > marker {
        open.push(opening - marker);
    }
    let bytes = text.as_bytes();
    let mut at = opening;
    while at < bytes.len() {
        if bytes[at] == b'`' {
            at += code(&text[at..]).map_or(1, |(_, used)| used);
            continue;
        }
        if bytes[at] != b'*' {
            at += 1;
            continue;
        }
        let length = run_length(&text[at..]);
        let before = text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace());
        let after = text[at + length..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace());
        if before {
            let mut left = length;
            while left > 0 {
                let Some(top) = open.last_mut() else { break };
                let taken = left.min(*top);
                *top -= taken;
                left -= taken;
                if *top == 0 {
                    open.pop();
                }
            }
            // A run with asterisks left has closed every run opened since this one.
            if left >= marker {
                let close = at + length - left;
                return Some((&text[marker..close], close + marker));
            }
        } else if after {
            open.push(length);
        }
        at += length;
    }
    None
}

/// How many asterisks `text` starts with.
fn run_length(text: &str) -> usize {
    text.bytes().take_while(|byte| *byte == b'*').count()
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;
