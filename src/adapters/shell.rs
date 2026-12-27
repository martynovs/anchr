//! Shell adapter: `# r[verify <id>]` directly above a case line opening with a configured word,
//! parsed with `tree-sitter-bash`.

use tree_sitter::Node;

use super::{
    effective_end_row, first_line_preview, flush, has_blank_line, parse, report_trailing,
    validate_markers,
};
use crate::finding::Finding;
use crate::link::{Link, verify_marker};

/// Scans a shell script for `# r[verify <id>]` directly above a line opening with one of
/// `case_words`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-bash` grammar fails to load.
pub fn scan(file: &str, text: &str, case_words: &[String]) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_bash::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut links = Vec::new();
    let mut findings = Vec::new();
    walk(
        tree.root_node(),
        file,
        text,
        &raw_lines,
        case_words,
        &mut links,
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn walk(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    case_words: &[String],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if node.kind() == "comment" {
        let Ok(comment_text) = node.utf8_text(source.as_bytes()) else {
            return;
        };
        let Some(id) = verify_marker(
            comment_text
                .strip_prefix('#')
                .unwrap_or(comment_text)
                .trim(),
        ) else {
            return;
        };
        let start = node.start_position();
        let own_line = raw_lines
            .get(start.row)
            .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
        let Some(mut valid) = validate_markers(
            vec![(id.to_string(), start.row + 1, own_line)],
            file,
            "case",
            findings,
        ) else {
            return;
        };

        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a shell case", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(word) = opening_word(next, source)
                && case_words.iter().any(|w| w == word)
            {
                let label: String = raw_lines
                    .get(start_row)
                    .copied()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(80)
                    .collect();
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "shell", &label));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, which does not open with a configured case word"),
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
            "a shell case",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, file, source, raw_lines, case_words, links, findings);
    }
}

fn opening_word<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    match node.kind() {
        "command" => node
            .child_by_field_name("name")?
            .utf8_text(source.as_bytes())
            .ok(),
        "redirected_statement" | "pipeline" | "list" | "negated_command" => {
            opening_word(node.named_child(0)?, source)
        }
        _ => None,
    }
}
