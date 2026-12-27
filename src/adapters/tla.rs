//! TLA+ adapter: `\* r[verify <id>]` directly above a TLA+ definition in `.tla` or in a `.cfg`
//! configuration header / above a TLC directive, parsed with `tree-sitter-tlaplus`.

use std::path::Path;

use tree_sitter::Node;

use super::{
    effective_end_row, first_line_preview, flush, has_blank_line, parse, report_trailing,
    validate_markers,
};
use crate::finding::Finding;
use crate::link::{Link, verify_marker};

/// Scans a TLA+ `.tla` module or `.cfg` configuration file for `\* r[verify <id>]`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-tlaplus` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_tlaplus::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let is_cfg = Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"));
    let mut links = Vec::new();
    let mut findings = Vec::new();
    if is_cfg {
        scan_cfg(
            tree.root_node(),
            file,
            text,
            &raw_lines,
            &mut links,
            &mut findings,
        );
    } else {
        walk_tla(
            tree.root_node(),
            file,
            text,
            &raw_lines,
            &mut links,
            &mut findings,
        );
    }
    findings.sort();
    (links, findings)
}

fn walk_tla(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "block_comment") {
        let Some(mut valid) = collect_tla_markers(node, file, source, raw_lines, findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(
                    file,
                    &mut valid,
                    "a blank line, not a TLA+ definition",
                    findings,
                );
                return;
            }
            if matches!(next.kind(), "comment" | "block_comment") {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(name) = def_name(next, source) {
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "tla", &name));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a TLA+ definition"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a TLA+ definition",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_tla(child, file, source, raw_lines, links, findings);
    }
}

fn def_name(node: Node<'_>, source: &str) -> Option<String> {
    let target = if node.kind() == "local_definition" {
        let mut cursor = node.walk();
        node.named_children(&mut cursor).next()?
    } else {
        node
    };
    if !matches!(
        target.kind(),
        "operator_definition" | "function_definition" | "module_definition"
    ) {
        return None;
    }
    target
        .child_by_field_name("name")?
        .utf8_text(source.as_bytes())
        .ok()
        .map(str::to_string)
}

fn scan_cfg(
    root: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    let mut comment_rows = vec![false; raw_lines.len()];
    let mut markers_by_row: Vec<(usize, String, usize)> = Vec::new();
    collect_cfg_comments(
        root,
        file,
        source,
        raw_lines,
        &mut comment_rows,
        &mut markers_by_row,
        findings,
    );

    let first_code_row = raw_lines
        .iter()
        .enumerate()
        .find(|&(row, line)| {
            !comment_rows.get(row).copied().unwrap_or(false) && !line.trim().is_empty()
        })
        .map(|(row, _)| row);

    let has_any_directive = raw_lines.iter().enumerate().any(|(row, line)| {
        !comment_rows.get(row).copied().unwrap_or(false) && cfg_directive(line.trim()).is_some()
    });

    for (comment_end_row, id, marker_line) in markers_by_row {
        let marker_row = marker_line.saturating_sub(1);
        if first_code_row.is_none_or(|code_row| marker_row < code_row) {
            if has_any_directive {
                links.push(Link::recorded(id, file, marker_line, "tla", "header"));
            } else {
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!("`r[verify {id}]` is above an empty TLA+ configuration"),
                ));
            }
            continue;
        }
        let mut row = comment_end_row + 1;
        let mut resolved = false;
        while let Some(line) = raw_lines.get(row) {
            if comment_rows.get(row).copied().unwrap_or(false) {
                row += 1;
                continue;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!(
                        "`r[verify {id}]` is above a blank line, not a TLA+ configuration directive"
                    ),
                ));
                resolved = true;
                break;
            }
            if let Some(directive) = cfg_directive(trimmed) {
                links.push(Link::recorded(&id, file, marker_line, "tla", &directive));
            } else {
                let shown: String = trimmed.chars().take(60).collect();
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!(
                        "`r[verify {id}]` is above `{shown}`, not a TLA+ configuration directive"
                    ),
                ));
            }
            resolved = true;
            break;
        }
        if !resolved {
            findings.push(Finding::new(
                file,
                marker_line,
                format!(
                    "`r[verify {id}]` is above the end of the file, not a TLA+ configuration directive"
                ),
            ));
        }
    }
}

fn collect_cfg_comments(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    comment_rows: &mut [bool],
    markers: &mut Vec<(usize, String, usize)>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "block_comment") {
        let start = node.start_position();
        let end = node.end_position();
        for row in start.row..=end.row {
            let own_line = raw_lines.get(row).is_some_and(|l| {
                let before_ok =
                    row > start.row || l.get(..start.column).unwrap_or("").trim().is_empty();
                let after_ok = row < end.row || l.get(end.column..).unwrap_or("").trim().is_empty();
                before_ok && after_ok
            });
            if own_line && let Some(slot) = comment_rows.get_mut(row) {
                *slot = true;
            }
        }
        if let Some(valid) = collect_tla_markers(node, file, source, raw_lines, findings) {
            for (id, line) in valid {
                markers.push((effective_end_row(node), id, line));
            }
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_cfg_comments(
            child,
            file,
            source,
            raw_lines,
            comment_rows,
            markers,
            findings,
        );
    }
}

fn collect_tla_markers(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    findings: &mut Vec<Finding>,
) -> Option<Vec<(String, usize)>> {
    let Ok(text) = node.utf8_text(source.as_bytes()) else {
        return None;
    };
    let start = node.start_position();
    let end = node.end_position();
    let mut markers = Vec::new();
    if let Some(rest) = text.strip_prefix("\\*") {
        if let Some(id) = verify_marker(rest.trim()) {
            let own_line = raw_lines
                .get(start.row)
                .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
            markers.push((id.to_string(), start.row + 1, own_line));
        }
    } else if let Some(inner) = text.strip_prefix("(*").and_then(|s| s.strip_suffix("*)")) {
        for (offset, raw) in inner.split('\n').enumerate() {
            let row = start.row + offset;
            let cleaned = raw.trim().trim_start_matches('*').trim();
            if let Some(id) = verify_marker(cleaned) {
                let before_ok = offset > 0
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
                let after_ok = row < end.row
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(end.column..).unwrap_or("").trim().is_empty());
                markers.push((id.to_string(), row + 1, before_ok && after_ok));
            }
        }
    }
    validate_markers(markers, file, "declaration", findings)
}

const CFG_KEYWORDS: &[&str] = &[
    "SPECIFICATION",
    "INIT",
    "NEXT",
    "INVARIANT",
    "INVARIANTS",
    "PROPERTY",
    "PROPERTIES",
    "CONSTANT",
    "CONSTANTS",
    "CONSTRAINT",
    "CONSTRAINTS",
    "ACTION_CONSTRAINT",
    "ACTION_CONSTRAINTS",
    "SYMMETRY",
    "VIEW",
    "ALIAS",
    "CHECK_DEADLOCK",
    "POSTCONDITION",
];

fn cfg_directive(code: &str) -> Option<String> {
    let first = code.split_whitespace().next()?;
    CFG_KEYWORDS
        .contains(&first)
        .then(|| code.chars().take(80).collect())
}
