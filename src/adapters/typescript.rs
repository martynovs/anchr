//! JavaScript & TypeScript adapter: `// r[verify <id>]` directly above a `test`/`it` call
//! (including inside nested `describe`/`test.describe` blocks) or a standalone `{` brace block,
//! parsed with `tree-sitter-typescript`.

use std::path::Path;

use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Reads the links of one JavaScript or TypeScript file, `file` relative to the project root.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typescript` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let is_ts_only = Path::new(file).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("mts")
            || ext.eq_ignore_ascii_case("cts")
    });
    let language = if is_ts_only {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    } else {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    };
    let Some(tree) = parse(&language, text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut scanner = Scanner {
        file,
        source: text,
        raw_lines,
        links: Vec::new(),
        findings: Vec::new(),
    };
    scanner.walk(tree.root_node());
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallKind {
    Test,
    Describe,
}

struct Scanner<'a> {
    file: &'a str,
    source: &'a str,
    raw_lines: Vec<&'a str>,
    links: Vec<Link>,
    findings: Vec<Finding>,
}

impl Scanner<'_> {
    fn walk(&mut self, node: Node<'_>) {
        if node.kind() == "comment" {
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
                    "a blank line, not a test",
                    &mut self.findings,
                );
                return;
            }
            if node.kind() == "comment" {
                prev_end_row = effective_end_row(node);
                sibling = node.next_sibling();
                continue;
            }

            if node.kind() == "statement_block"
                && self
                    .raw_lines
                    .get(start_row)
                    .is_some_and(|l| l.trim() == "{")
            {
                let name = format!("block:{}", start_row + 1);
                for (id, line) in valid {
                    self.links
                        .push(Link::recorded(id, self.file, line, "js", &name));
                }
                return;
            }

            if let Some(call) = unwrap_call_statement(node)
                && let Some(kind) = classify_call(call, self.source)
            {
                match kind {
                    CallKind::Describe => {
                        flush(
                            self.file,
                            &mut valid,
                            "a describe block, not a test",
                            &mut self.findings,
                        );
                    }
                    CallKind::Test => {
                        if let Some(title) = first_string_arg(call, self.source) {
                            let mut parts = enclosing_describes(call, self.source);
                            parts.push(title);
                            let full_name = parts.join(" › ");
                            for (id, line) in valid {
                                self.links.push(Link::path_test(
                                    id, self.file, line, self.file, &full_name,
                                ));
                            }
                        } else {
                            let shown = first_line_preview(node, &self.raw_lines);
                            flush(
                                self.file,
                                &mut valid,
                                &format!("`{shown}`, not a test with a literal name"),
                                &mut self.findings,
                            );
                        }
                    }
                }
                return;
            }

            let shown = first_line_preview(node, &self.raw_lines);
            flush(
                self.file,
                &mut valid,
                &format!("`{shown}`, not a test"),
                &mut self.findings,
            );
            return;
        }

        report_trailing(
            self.file,
            &mut valid,
            prev_end_row,
            &self.raw_lines,
            "a test",
            &mut self.findings,
        );
    }
}

fn unwrap_call_statement(node: Node<'_>) -> Option<Node<'_>> {
    let candidate = if node.kind() == "expression_statement" {
        node.named_child(0)?
    } else {
        node
    };
    (candidate.kind() == "call_expression").then_some(candidate)
}

const TEST_MODIFIERS: &[&str] = &[
    "skip",
    "only",
    "todo",
    "failing",
    "fail",
    "fixme",
    "slow",
    "concurrent",
    "serial",
];

const DESCRIBE_MODIFIERS: &[&str] = &[
    "skip",
    "only",
    "todo",
    "serial",
    "parallel",
    "fixme",
    "concurrent",
];

const CALL_MODIFIERS: &[&str] = &["if", "skipIf"];

fn classify_call(call: Node<'_>, source: &str) -> Option<CallKind> {
    let func = call.child_by_field_name("function")?;
    classify_callee(func, source)
}

fn classify_callee(node: Node<'_>, source: &str) -> Option<CallKind> {
    match node.kind() {
        "identifier" => match node.utf8_text(source.as_bytes()).ok()? {
            "test" | "it" => Some(CallKind::Test),
            "describe" => Some(CallKind::Describe),
            _ => None,
        },
        "member_expression" => {
            let obj = node.child_by_field_name("object")?;
            let prop = node
                .child_by_field_name("property")?
                .utf8_text(source.as_bytes())
                .ok()?;
            if obj.kind() == "identifier"
                && obj.utf8_text(source.as_bytes()).ok() == Some("test")
                && prop == "describe"
            {
                return Some(CallKind::Describe);
            }
            let base = classify_callee(obj, source)?;
            let allowed = match base {
                CallKind::Test => TEST_MODIFIERS,
                CallKind::Describe => DESCRIBE_MODIFIERS,
            };
            allowed.contains(&prop).then_some(base)
        }
        "call_expression" => {
            let inner_fn = node.child_by_field_name("function")?;
            if inner_fn.kind() != "member_expression" {
                return None;
            }
            let obj = inner_fn.child_by_field_name("object")?;
            let prop = inner_fn
                .child_by_field_name("property")?
                .utf8_text(source.as_bytes())
                .ok()?;
            if !CALL_MODIFIERS.contains(&prop) {
                return None;
            }
            classify_callee(obj, source)
        }
        _ => None,
    }
}

fn first_string_arg(call: Node<'_>, source: &str) -> Option<String> {
    let args = call.child_by_field_name("arguments")?;
    let first = args.named_child(0)?;
    match first.kind() {
        "string" => {
            let text = first.utf8_text(source.as_bytes()).ok()?;
            unescape_quoted(text)
        }
        "template_string" => {
            let mut cursor = first.walk();
            if first
                .children(&mut cursor)
                .any(|c| c.kind() == "template_substitution")
            {
                return None;
            }
            let text = first.utf8_text(source.as_bytes()).ok()?;
            unescape_quoted(text)
        }
        _ => None,
    }
}

fn unescape_quoted(s: &str) -> Option<String> {
    let mut chars = s.chars();
    let quote = chars.next()?;
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let escaped = chars.next()?;
            match escaped {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                '`' => out.push('`'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else if c == quote {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn enclosing_describes(node: Node<'_>, source: &str) -> Vec<String> {
    let mut titles = Vec::new();
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() == "call_expression"
            && classify_call(parent, source) == Some(CallKind::Describe)
            && let Some(title) = first_string_arg(parent, source)
        {
            titles.push(title);
        }
        current = parent.parent();
    }
    titles.reverse();
    titles
}
