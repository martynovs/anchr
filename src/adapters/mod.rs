//! Source language adapters, all parsed with `tree-sitter`.

pub mod csharp;
pub mod likec4;
pub mod quint;
pub mod rust;
pub mod shell;
pub mod tla;
pub mod typescript;
pub mod typespec;

use tree_sitter::{Language, Node, Parser, Tree};

use crate::finding::Finding;
use crate::id;
use crate::link::verify_marker;

pub(crate) fn parse(language: &Language, text: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(language)
        .expect("bundled tree-sitter grammar loads");
    parser.parse(text, None)
}

/// Returns the last 0-based line occupied by `node`, normalizing tokens whose `end_position` lands
/// at column 0 of the following line (trailing newline included in the token).
pub(crate) fn effective_end_row(node: Node<'_>) -> usize {
    let start = node.start_position();
    let end = node.end_position();
    if end.row > start.row && end.column == 0 {
        end.row - 1
    } else {
        end.row
    }
}

/// Whether there is any blank line strictly between `prev_end_row` and `next_start_row`.
pub(crate) fn has_blank_line(
    raw_lines: &[&str],
    prev_end_row: usize,
    next_start_row: usize,
) -> bool {
    if next_start_row <= prev_end_row + 1 {
        return false;
    }
    raw_lines
        .get(prev_end_row + 1..next_start_row.min(raw_lines.len()))
        .is_some_and(|slice| slice.iter().any(|l| l.trim().is_empty()))
}

/// Extracts `(id, 1-based line, is_own_line)` for every `r[verify <id>]` in a `//` or `/* */`
/// comment node.
pub(crate) fn c_comment_markers(
    comment: Node<'_>,
    source: &str,
    raw_lines: &[&str],
) -> Vec<(String, usize, bool)> {
    let Ok(text) = comment.utf8_text(source.as_bytes()) else {
        return Vec::new();
    };
    let start = comment.start_position();
    let end = comment.end_position();

    if let Some(rest) = text.strip_prefix("//") {
        let body = rest.strip_prefix(['/', '!']).unwrap_or(rest).trim();
        let Some(id) = verify_marker(body) else {
            return Vec::new();
        };
        let own_line = raw_lines
            .get(start.row)
            .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
        return vec![(id.to_string(), start.row + 1, own_line)];
    }

    if let Some(inner) = text.strip_prefix("/*").and_then(|s| s.strip_suffix("*/")) {
        let mut out = Vec::new();
        for (offset, raw) in inner.split('\n').enumerate() {
            let row = start.row + offset;
            let cleaned = raw.trim().trim_start_matches(['*', '!']).trim();
            if let Some(id) = verify_marker(cleaned) {
                let before_ok = offset > 0
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
                let after_ok = row < end.row
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(end.column..).unwrap_or("").trim().is_empty());
                out.push((id.to_string(), row + 1, before_ok && after_ok));
            }
        }
        return out;
    }

    Vec::new()
}

pub(crate) fn validate_markers(
    markers: Vec<(String, usize, bool)>,
    file: &str,
    noun: &str,
    findings: &mut Vec<Finding>,
) -> Option<Vec<(String, usize)>> {
    if markers.is_empty() {
        return None;
    }
    let mut valid = Vec::new();
    for (id, line, own_line) in markers {
        if !own_line {
            findings.push(Finding::new(
                file,
                line,
                format!("`r[verify {id}]` must sit on a line of its own above the {noun}"),
            ));
        } else if !id::is_valid(&id) {
            findings.push(Finding::new(
                file,
                line,
                format!("malformed requirement id `{id}` in `r[verify {id}]`"),
            ));
        } else {
            valid.push((id, line));
        }
    }
    (!valid.is_empty()).then_some(valid)
}

pub(crate) fn flush(
    file: &str,
    pending: &mut Vec<(String, usize)>,
    what: &str,
    findings: &mut Vec<Finding>,
) {
    for (id, line) in std::mem::take(pending) {
        findings.push(Finding::new(
            file,
            line,
            format!("`r[verify {id}]` is above {what}"),
        ));
    }
}

pub(crate) fn report_trailing(
    file: &str,
    valid: &mut Vec<(String, usize)>,
    prev_end_row: usize,
    raw_lines: &[&str],
    expected: &str,
    findings: &mut Vec<Finding>,
) {
    if has_blank_line(raw_lines, prev_end_row, raw_lines.len()) {
        flush(
            file,
            valid,
            &format!("a blank line, not {expected}"),
            findings,
        );
    } else {
        flush(
            file,
            valid,
            &format!("the end of the file, not {expected}"),
            findings,
        );
    }
}

pub(crate) fn first_line_preview(node: Node<'_>, raw_lines: &[&str]) -> String {
    raw_lines
        .get(node.start_position().row)
        .copied()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect()
}
