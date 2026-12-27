//! C# adapter: `// r[verify <id>]` directly above an `NUnit`, `xUnit`, or `MSTest` method, named as
//! `<Namespace>.<Class>[+<Nested>]` + `<Method>` to match JUnit XML `classname` and `name`,
//! parsed with `tree-sitter-c-sharp`.

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Reads the links of one C# file, `file` relative to the project root. `attributes` are the
/// attribute names that mark a method as a test (e.g. `Fact`, `Theory`, `Test`, `TestCase`).
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-c-sharp` grammar fails to load.
pub fn scan(file: &str, text: &str, attributes: &[String]) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_c_sharp::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut scanner = Scanner {
        file,
        source: text,
        raw_lines,
        attributes,
        links: Vec::new(),
        findings: Vec::new(),
    };
    scanner.walk(tree.root_node());
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

struct Scanner<'a> {
    file: &'a str,
    source: &'a str,
    raw_lines: Vec<&'a str>,
    attributes: &'a [String],
    links: Vec<Link>,
    findings: Vec<Finding>,
}

impl Scanner<'_> {
    fn walk(&mut self, node: Node<'_>) {
        if matches!(node.kind(), "comment" | "documentation_comment") {
            self.visit_comment(node);
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child);
        }
    }

    fn visit_comment(&mut self, comment: Node<'_>) {
        let markers = c_comment_markers(comment, self.source, &self.raw_lines);
        let Some(mut valid) = validate_markers(markers, self.file, "test", &mut self.findings)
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
                    "a blank line, not a test method",
                    &mut self.findings,
                );
                return;
            }
            if matches!(node.kind(), "comment" | "documentation_comment") {
                prev_end_row = effective_end_row(node);
                sibling = node.next_sibling();
                continue;
            }
            if node.kind() == "method_declaration" {
                self.link_method(node, &mut valid);
                return;
            }
            let shown = first_line_preview(node, &self.raw_lines);
            flush(
                self.file,
                &mut valid,
                &format!("`{shown}`, not a test method"),
                &mut self.findings,
            );
            return;
        }

        report_trailing(
            self.file,
            &mut valid,
            prev_end_row,
            &self.raw_lines,
            "a test method",
            &mut self.findings,
        );
    }

    fn link_method(&mut self, method: Node<'_>, valid: &mut Vec<(String, usize)>) {
        let name = method
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(self.source.as_bytes()).ok())
            .unwrap_or("");
        if !has_test_attribute(method, self.source, self.attributes) {
            flush(
                self.file,
                valid,
                &format!("method `{name}`, which has no test attribute"),
                &mut self.findings,
            );
            return;
        }
        let classname = enclosing_classname(method, self.source);
        for (id, line) in std::mem::take(valid) {
            self.links
                .push(Link::test(id, self.file, line, &classname, name));
        }
    }
}

fn has_test_attribute(method: Node<'_>, source: &str, allowed: &[String]) -> bool {
    let mut cursor = method.walk();
    for child in method.children(&mut cursor) {
        if child.kind() != "attribute_list" {
            continue;
        }
        let mut attr_cursor = child.walk();
        for attr in child.children(&mut attr_cursor) {
            if attr.kind() == "attribute"
                && let Some(raw) = attr
                    .child_by_field_name("name")
                    .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                && matches_attribute(raw, allowed)
            {
                return true;
            }
        }
    }
    false
}

fn matches_attribute(raw: &str, allowed: &[String]) -> bool {
    let short = raw
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(raw)
        .strip_suffix("Attribute")
        .unwrap_or_else(|| raw.rsplit(['.', ':']).next().unwrap_or(raw));
    allowed.iter().any(|candidate| {
        let norm = candidate.strip_suffix("Attribute").unwrap_or(candidate);
        raw == candidate || short == norm
    })
}

fn enclosing_classname(node: Node<'_>, source: &str) -> String {
    let mut types = Vec::new();
    let mut namespaces = Vec::new();
    let mut current = node.parent();

    while let Some(parent) = current {
        match parent.kind() {
            "class_declaration"
            | "struct_declaration"
            | "record_declaration"
            | "record_struct_declaration" => {
                if let Some(name) = parent
                    .child_by_field_name("name")
                    .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                {
                    types.push(name.to_string());
                }
            }
            "namespace_declaration" | "file_scoped_namespace_declaration" => {
                if let Some(name) = parent
                    .child_by_field_name("name")
                    .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                {
                    namespaces.push(name.to_string());
                }
            }
            "compilation_unit" => break,
            _ => {}
        }
        current = parent.parent();
    }

    types.reverse();
    namespaces.reverse();
    let type_path = types.join("+");
    if namespaces.is_empty() {
        type_path
    } else {
        format!("{}.{type_path}", namespaces.join("."))
    }
}
