//! TypeSpec adapter: `// r[verify <id>]` directly above an `op` or `model` declaration
//! (decorators allowed between), parsed with `tree-sitter-typespec`.

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Scans a TypeSpec file for `// r[verify <id>]` above an `op` or `model` declaration.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typespec` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_typespec::LANGUAGE.into(), text) else {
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
    if matches!(node.kind(), "single_line_comment" | "multi_line_comment") {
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
                    "a blank line, not a TypeSpec `op` or `model`",
                    findings,
                );
                return;
            }
            if matches!(
                next.kind(),
                "single_line_comment" | "multi_line_comment" | "decorator" | "decorator_list"
            ) {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(decl) = declaration(next, source) {
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "typespec", &decl));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a TypeSpec `op` or `model`"),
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
            "a TypeSpec `op` or `model`",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, file, source, raw_lines, links, findings);
    }
}

fn declaration(node: Node<'_>, source: &str) -> Option<String> {
    let kw = match node.kind() {
        "operation_statement" => "op",
        "model_statement" => "model",
        _ => return None,
    };
    let name = node
        .child_by_field_name("name")
        .or_else(|| {
            let mut cursor = node.walk();
            node.children(&mut cursor)
                .find(|c| c.kind() == "identifier")
        })
        .and_then(|n| n.utf8_text(source.as_bytes()).ok())?;
    Some(format!("{kw} {name}"))
}
