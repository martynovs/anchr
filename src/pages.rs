//! Requirements in Markdown pages: `r[<id>]` or a heading `` #### `<id>` `` (levels 4–6)
//! directly before a paragraph.

use crate::finding::Finding;
use crate::id;

/// A requirement a page defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub file: String,
    pub line: usize,
}

/// A parsed requirement marker line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker<'a> {
    /// Classic `r[<id>]` marker (must sit directly above a paragraph with no blank line).
    Tag(&'a str),
    /// Heading marker `` #### `<id>` `` (levels 4–6; one optional blank line allowed before the
    /// paragraph).
    Heading(&'a str),
}

impl<'a> Marker<'a> {
    pub fn id(self) -> &'a str {
        match self {
            Marker::Tag(id) | Marker::Heading(id) => id,
        }
    }
}

/// Parses a trimmed Markdown line as a requirement marker, if it is one.
pub fn parse_marker(line: &str) -> Option<Marker<'_>> {
    if let Some(id) = tag_marker(line) {
        return Some(Marker::Tag(id));
    }
    heading_marker(line).map(Marker::Heading)
}

/// Reads the requirements of one page and the findings about its markers.
pub fn scan(file: &str, text: &str) -> (Vec<Requirement>, Vec<Finding>) {
    let lines: Vec<&str> = text.lines().collect();
    let mut requirements = Vec::new();
    let mut findings = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if let Some(open) = fence {
            if closes(line, open) {
                fence = None;
            }
            continue;
        }
        if let Some(open) = opens(line) {
            fence = Some(open);
            continue;
        }
        let Some(found) = parse_marker(line) else {
            continue;
        };
        let id = found.id();
        let number = index + 1;
        if !id::is_valid(id) {
            findings.push(Finding::new(
                file,
                number,
                format!("malformed requirement id `{id}`"),
            ));
            continue;
        }
        let has_para = match found {
            Marker::Tag(_) => lines
                .get(index + 1)
                .is_some_and(|next| is_paragraph(next.trim())),
            Marker::Heading(_) => {
                let next_idx = if lines.get(index + 1).is_some_and(|l| l.trim().is_empty()) {
                    index + 2
                } else {
                    index + 1
                };
                lines
                    .get(next_idx)
                    .is_some_and(|next| is_paragraph(next.trim()))
            }
        };
        if !has_para {
            findings.push(Finding::new(
                file,
                number,
                format!("requirement `{id}` is above no paragraph"),
            ));
            continue;
        }
        requirements.push(Requirement {
            id: id.to_string(),
            file: file.to_string(),
            line: number,
        });
    }
    (requirements, findings)
}

fn tag_marker(line: &str) -> Option<&str> {
    line.strip_prefix("r[")?
        .strip_suffix(']')
        .filter(|inner| !inner.contains(']'))
}

/// Parses a level 4–6 ATX heading whose whole text is a valid backtick-wrapped requirement id,
/// e.g. `` #### `backend.kept` ``.
fn heading_marker(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if !(4..=6).contains(&hashes) {
        return None;
    }
    let rest = line.get(hashes..)?.strip_prefix(' ')?.trim();
    let inner = rest.strip_prefix('`')?.strip_suffix('`')?;
    (!inner.contains('`') && id::is_valid(inner)).then_some(inner)
}

fn is_paragraph(line: &str) -> bool {
    !line.is_empty() && !line.starts_with('#') && parse_marker(line).is_none()
}

pub(crate) fn opens(line: &str) -> Option<(char, usize)> {
    let fence_char = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = line.chars().take_while(|c| *c == fence_char).count();
    (length >= 3).then_some((fence_char, length))
}

pub(crate) fn closes(line: &str, (fence_char, length): (char, usize)) -> bool {
    let run = line.chars().take_while(|c| *c == fence_char).count();
    run >= length && line.get(run..).is_some_and(|rest| rest.trim().is_empty())
}
