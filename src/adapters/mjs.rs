//! `.mjs` adapter: `// r[verify <id>]` directly above a brace block (`{` alone on its line),
//! parsed with `tree-sitter-typescript`.

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Scans an `.mjs` file for `// r[verify <id>]` above a brace block (`{` alone on its line).
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typescript` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), text) else {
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
    if node.kind() == "comment" {
        let markers = c_comment_markers(node, source, raw_lines);
        let Some(mut valid) = validate_markers(markers, file, "declaration", findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a `{` block", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if next.kind() == "statement_block"
                && raw_lines.get(start_row).is_some_and(|l| l.trim() == "{")
            {
                let name = format!("block:{}", start_row + 1);
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "mjs", &name));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a `{{` block"),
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
            "a `{` block",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, file, source, raw_lines, links, findings);
    }
}
