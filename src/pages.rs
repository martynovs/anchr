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

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> Vec<String> {
        scan("p.md", text).0.into_iter().map(|r| r.id).collect()
    }

    fn findings(text: &str) -> Vec<String> {
        scan("p.md", text)
            .1
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn marker_before_a_paragraph_defines_a_requirement() {
        let (reqs, found) = scan(
            "p.md",
            "# Title\n\nr[gate.junit]\nThe gate writes a JUnit.\n",
        );
        assert_eq!(
            reqs,
            [Requirement {
                id: "gate.junit".into(),
                file: "p.md".into(),
                line: 3
            }]
        );
        assert!(found.is_empty());
    }

    #[test]
    fn sub_ids_are_requirements_too() {
        let text = "r[a.b]\nWhole.\n\nr[a.b.c]\nCase.\n";
        assert_eq!(ids(text), ["a.b", "a.b.c"]);
    }

    #[test]
    fn marker_with_surrounding_spaces_still_counts() {
        assert_eq!(ids("  r[a.b]  \nText.\n"), ["a.b"]);
    }

    #[test]
    fn malformed_id_is_a_finding() {
        assert_eq!(
            findings("r[Bad_Id]\nText.\n"),
            ["p.md:1: malformed requirement id `Bad_Id`"]
        );
        assert!(ids("r[Bad_Id]\nText.\n").is_empty());
    }

    #[test]
    fn marker_above_a_blank_line_or_the_end_is_a_finding() {
        assert_eq!(
            findings("r[a.b]\n\nText.\n"),
            ["p.md:1: requirement `a.b` is above no paragraph"]
        );
        assert_eq!(
            findings("r[a.b]"),
            ["p.md:1: requirement `a.b` is above no paragraph"]
        );
    }

    #[test]
    fn marker_above_a_heading_or_another_marker_is_a_finding() {
        assert_eq!(
            findings("r[a.b]\n# Head\n"),
            ["p.md:1: requirement `a.b` is above no paragraph"]
        );
        assert_eq!(
            findings("r[a.b]\nr[a.c]\nText.\n"),
            ["p.md:1: requirement `a.b` is above no paragraph"]
        );
    }

    #[test]
    fn marker_in_a_fenced_block_is_not_a_marker() {
        let text = "```\nr[a.b]\nText.\n```\n~~~md\nr[a.c]\nText.\n~~~\nr[a.d]\nText.\n";
        assert_eq!(ids(text), ["a.d"]);
    }

    #[test]
    fn marker_in_a_code_span_or_in_prose_is_not_a_marker() {
        assert!(
            ids("Write `r[a.b]` above a paragraph.\nThe line r[a.b] is a marker.\n").is_empty()
        );
    }

    #[test]
    fn longer_fence_is_closed_only_by_a_fence_as_long() {
        let text = "````\n```\nr[a.b]\nText.\n````\nr[a.c]\nText.\n";
        assert_eq!(ids(text), ["a.c"]);
    }
}
