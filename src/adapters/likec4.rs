//! LikeC4 adapter: links `.c4` architecture elements to the requirements they carry, via either
//! `// r[verify <id>]` directly above an element / `extend` block or `metadata { requirements ... }`
//! inside an element, parsed with `tree-sitter-likec4`.

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::id;

/// An architecture element carrying a requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carry {
    pub id: String,
    pub element: String,
    pub file: String,
    pub line: usize,
}

/// Scans a LikeC4 `.c4` file for requirements carried by architecture elements.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-likec4` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Carry>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_likec4::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut scanner = Scanner {
        file,
        source: text,
        raw_lines,
        carries: Vec::new(),
        findings: Vec::new(),
    };
    scanner.walk(tree.root_node());
    scanner.findings.sort();
    (scanner.carries, scanner.findings)
}

struct Scanner<'a> {
    file: &'a str,
    source: &'a str,
    raw_lines: Vec<&'a str>,
    carries: Vec<Carry>,
    findings: Vec<Finding>,
}

impl Scanner<'_> {
    fn walk(&mut self, node: Node<'_>) {
        match node.kind() {
            "comment" => {
                self.visit_comment(node);
                return;
            }
            "metadata_attribute" => {
                self.visit_metadata(node);
                return;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child);
        }
    }

    fn visit_comment(&mut self, comment: Node<'_>) {
        let markers = c_comment_markers(comment, self.source, &self.raw_lines);
        let Some(mut valid) = validate_markers(markers, self.file, "element", &mut self.findings)
        else {
            return;
        };

        let mut prev_end_row = effective_end_row(comment);
        let mut sibling = comment.next_sibling();

        while let Some(node) = sibling {
            let start_row = node.start_position().row;
            if has_blank_line(&self.raw_lines, prev_end_row, start_row) {
                flush(
                    self.file,
                    &mut valid,
                    "a blank line, not a LikeC4 element",
                    &mut self.findings,
                );
                return;
            }
            if node.kind() == "comment" {
                prev_end_row = effective_end_row(node);
                sibling = node.next_sibling();
                continue;
            }
            if let Some(element) = element_fqn(node, self.source) {
                for (req_id, line) in valid {
                    self.carries.push(Carry {
                        id: req_id,
                        element: element.clone(),
                        file: self.file.to_string(),
                        line,
                    });
                }
                return;
            }
            let shown = first_line_preview(node, &self.raw_lines);
            flush(
                self.file,
                &mut valid,
                &format!("`{shown}`, not a LikeC4 element"),
                &mut self.findings,
            );
            return;
        }

        report_trailing(
            self.file,
            &mut valid,
            prev_end_row,
            &self.raw_lines,
            "a LikeC4 element",
            &mut self.findings,
        );
    }

    fn visit_metadata(&mut self, attr: Node<'_>) {
        let key = attr
            .child_by_field_name("key")
            .and_then(|n| n.utf8_text(self.source.as_bytes()).ok())
            .unwrap_or("");
        if key != "requirements" {
            return;
        }
        let Some(element) = enclosing_element_fqn(attr, self.source) else {
            return;
        };
        let mut values = Vec::new();
        collect_strings(attr, self.source, &mut values);
        for (raw, line) in values {
            let req_id = unquote(&raw);
            if id::is_valid(req_id) {
                self.carries.push(Carry {
                    id: req_id.to_string(),
                    element: element.clone(),
                    file: self.file.to_string(),
                    line,
                });
            } else {
                self.findings.push(Finding::new(
                    self.file,
                    line,
                    format!(
                        "malformed requirement id `{req_id}` in LikeC4 element `{element}` metadata"
                    ),
                ));
            }
        }
    }
}

fn element_fqn(node: Node<'_>, source: &str) -> Option<String> {
    let target = if node.kind() == "model_element" {
        node.named_child(0)?
    } else {
        node
    };
    let local = element_local_name(target, source)?;
    let mut parts = enclosing_element_parts(target, source);
    parts.push(local);
    Some(parts.join("."))
}

fn enclosing_element_fqn(node: Node<'_>, source: &str) -> Option<String> {
    let parts = enclosing_element_parts(node, source);
    (!parts.is_empty()).then(|| parts.join("."))
}

fn enclosing_element_parts(node: Node<'_>, source: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = node.parent();
    while let Some(parent) = current {
        if let Some(name) = element_local_name(parent, source) {
            parts.push(name);
        }
        current = parent.parent();
    }
    parts.reverse();
    parts
}

fn element_local_name(node: Node<'_>, source: &str) -> Option<String> {
    match node.kind() {
        "element" => node
            .child_by_field_name("name")?
            .utf8_text(source.as_bytes())
            .ok()
            .map(str::to_string),
        "extend_element_or_relation" => {
            let mut cursor = node.walk();
            let mut has_element_body = false;
            let mut target = None;
            for child in node.children(&mut cursor) {
                match child.kind() {
                    "extend_element_body" => has_element_body = true,
                    "strict_fqn_element_ref" | "fqn_ref" if target.is_none() => {
                        target = child.utf8_text(source.as_bytes()).ok().map(str::to_string);
                    }
                    _ => {}
                }
            }
            has_element_body.then_some(target).flatten()
        }
        _ => None,
    }
}

fn collect_strings(node: Node<'_>, source: &str, out: &mut Vec<(String, usize)>) {
    if node.kind() == "string" {
        if let Ok(text) = node.utf8_text(source.as_bytes()) {
            out.push((text.to_string(), node.start_position().row + 1));
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_strings(child, source, out);
    }
}

fn unquote(raw: &str) -> &str {
    raw.trim_matches(['\'', '"']).trim()
}
