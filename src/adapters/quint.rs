//! Quint adapter: `// r[verify <id>]` directly above a Quint `val` declaration, parsed with
//! `tree-sitter-quint`.

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Scans a Quint file for `// r[verify <id>]` above a `val` declaration.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-quint` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_quint::LANGUAGE.into(), text) else {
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
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "documentation_comment") {
        let markers = c_comment_markers(node, source, raw_lines);
        let Some(mut valid) = validate_markers(markers, file, "declaration", findings) else {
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
                    "a blank line, not a Quint `val`",
                    findings,
                );
                return;
            }
            if matches!(next.kind(), "comment" | "documentation_comment") {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(name) = val_name(next, source) {
                let label = format!("val {name}");
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "quint", &label));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a Quint `val`"),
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
            "a Quint `val`",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, file, source, raw_lines, links, findings);
    }
}

fn val_name(node: Node<'_>, source: &str) -> Option<String> {
    if !matches!(node.kind(), "value_definition" | "operator_definition") {
        return None;
    }
    let mut has_val = node.kind() == "value_definition";
    let mut ident = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "val" {
            has_val = true;
        } else if child.kind() == "identifier" && ident.is_none() {
            ident = child.utf8_text(source.as_bytes()).ok().map(str::to_string);
        }
    }
    if has_val { ident } else { None }
}
