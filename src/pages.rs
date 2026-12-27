//! Requirements in Markdown pages: a line `r[<id>]` before a paragraph.

use crate::finding::Finding;
use crate::id;

/// A requirement a page defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub file: String,
    pub line: usize,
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
        let Some(id) = marker(line) else { continue };
        let number = index + 1;
        if !id::is_valid(id) {
            findings.push(Finding::new(
                file,
                number,
                format!("malformed requirement id `{id}`"),
            ));
            continue;
        }
        if !lines
            .get(index + 1)
            .is_some_and(|next| is_paragraph(next.trim()))
        {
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

/// The id of a line that is a requirement marker, `r[<id>]`, whether or not the id is well formed.
fn marker(line: &str) -> Option<&str> {
    line.strip_prefix("r[")?
        .strip_suffix(']')
        .filter(|inner| !inner.contains(']'))
}

fn is_paragraph(line: &str) -> bool {
    !line.is_empty() && !line.starts_with('#') && marker(line).is_none()
}

fn opens(line: &str) -> Option<(char, usize)> {
    let fence_char = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = line.chars().take_while(|c| *c == fence_char).count();
    (length >= 3).then_some((fence_char, length))
}

fn closes(line: &str, (fence_char, length): (char, usize)) -> bool {
    let run = line.chars().take_while(|c| *c == fence_char).count();
    run >= length && line.get(run..).is_some_and(|rest| rest.trim().is_empty())
}
