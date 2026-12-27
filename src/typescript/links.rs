//! Links in TypeScript source: `// r[verify <id>]` directly above a `bun test` or Playwright
//! test case, including cases inside nested `describe` blocks, parsed with
//! `tree-sitter-typescript`.

use tree_sitter::{Node, Parser};

use crate::finding::Finding;
use crate::id;
use crate::link::{Link, verify_marker};

/// Reads the links of one TypeScript file, `file` relative to the project root.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typescript` grammar fails to load.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let mut parser = Parser::new();
    let is_jsx = std::path::Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tsx") || ext.eq_ignore_ascii_case("jsx"));
    let language = if is_jsx {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    };
    parser
        .set_language(&language)
        .expect("tree-sitter-typescript grammar loads");
    let Some(tree) = parser.parse(text, None) else {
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
        let markers = comment_markers(comment, self.source, &self.raw_lines);
        if markers.is_empty() {
            return;
        }
        let mut valid = Vec::new();
        for (id, line, own_line) in markers {
            if !own_line {
                self.findings.push(Finding::new(
                    self.file,
                    line,
                    format!("`r[verify {id}]` must sit on a line of its own above the test"),
                ));
            } else if !id::is_valid(&id) {
                self.findings.push(Finding::new(
                    self.file,
                    line,
                    format!("malformed requirement id `{id}` in `r[verify {id}]`"),
                ));
            } else {
                valid.push((id, line));
            }
        }
        if valid.is_empty() {
            return;
        }

        let mut prev_end_row = comment.end_position().row;
        let mut sibling = comment.next_sibling();

        while let Some(node) = sibling {
            let start_row = node.start_position().row;
            if has_blank_line(&self.raw_lines, prev_end_row, start_row) {
                self.report_all(valid, "a blank line, not a test");
                return;
            }
            if node.kind() == "comment" {
                prev_end_row = node.end_position().row;
                sibling = node.next_sibling();
                continue;
            }

            if let Some(call) = unwrap_call_statement(node)
                && let Some(kind) = classify_call(call, self.source)
            {
                match kind {
                    CallKind::Describe => {
                        self.report_all(valid, "a describe block, not a test");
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
                            let shown = first_line_preview(node, self.source);
                            self.report_all(
                                valid,
                                &format!("`{shown}`, not a test with a literal name"),
                            );
                        }
                    }
                }
                return;
            }

            let shown = first_line_preview(node, self.source);
            self.report_all(valid, &format!("`{shown}`, not a test"));
            return;
        }

        if has_blank_line(&self.raw_lines, prev_end_row, self.raw_lines.len()) {
            self.report_all(valid, "a blank line, not a test");
        } else {
            self.report_all(valid, "the end of the file, not a test");
        }
    }

    fn report_all(&mut self, markers: Vec<(String, usize)>, what: &str) {
        for (id, line) in markers {
            self.findings.push(Finding::new(
                self.file,
                line,
                format!("`r[verify {id}]` is above {what}"),
            ));
        }
    }
}

/// Extracts `(id, 1-based line, is_own_line)` for every `r[verify <id>]` in a JS/TS comment node.
pub(crate) fn comment_markers(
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
        let Some(id) = verify_marker(rest.trim()) else {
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
                out.push((id.to_string(), row + 1, before_ok && after_ok));
            }
        }
        return out;
    }

    Vec::new()
}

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

/// Classifies a `call_expression` as a `Test` call (`test(...)`, `it(...)`, with modifiers) or a
/// `Describe` call (`describe(...)`, `test.describe(...)`, with modifiers).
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
        // Conditional call modifiers: `test.if(cond)(...)`, `describe.skipIf(cond)(...)`.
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

/// Extracts the first argument of `call` if it is a static string or template literal.
fn first_string_arg(call: Node<'_>, source: &str) -> Option<String> {
    let args = call.child_by_field_name("arguments")?;
    let first = args.named_child(0)?;
    match first.kind() {
        "string" => {
            let text = first.utf8_text(source.as_bytes()).ok()?;
            unescape_quoted(text)
        }
        "template_string" => {
            // Reject dynamic template literals containing `${...}`.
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

/// Enclosing `describe(...)` / `test.describe(...)` titles from outermost to innermost.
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

fn first_line_preview(node: Node<'_>, source: &str) -> String {
    let text = node.utf8_text(source.as_bytes()).unwrap_or("");
    let first_line = text.lines().next().unwrap_or("").trim();
    first_line.chars().take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_ts(text: &str) -> (Vec<(String, String)>, Vec<String>) {
        let (links, findings) = scan("tests/sample.test.ts", text);
        (
            links
                .into_iter()
                .map(|l| (l.id, format!("{} {}", l.binary, l.name)))
                .collect(),
            findings.iter().map(ToString::to_string).collect(),
        )
    }

    fn link(id: &str, name: &str) -> (String, String) {
        (id.to_string(), format!("tests/sample.test.ts {name}"))
    }

    #[test]
    fn top_level_bun_and_playwright_tests_are_linked() {
        let text = r#"
// r[verify a.one]
test("top level", () => {});

// r[verify a.two]
it('single quoted', async () => {});

// r[verify a.three]
test(`template title`, async ({ page }) => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.one", "top level"),
                link("a.two", "single quoted"),
                link("a.three", "template title"),
            ]
        );
    }

    #[test]
    fn nested_describe_and_test_describe_blocks_join_with_guillemet() {
        let text = r#"
describe("outer", () => {
  // r[verify a.outer]
  it("in outer", () => {});

  test.describe("inner", { tag: "@smoke" }, () => {
    // r[verify a.deep]
    test("deep case", async ({ page }) => {
      const x = { a: (1 + 2) };
      const re = /don't/;
    });
  });

  // r[verify a.after]
  test("after inner", () => {});
});

// r[verify a.top]
test("outside", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.outer", "outer › in outer"),
                link("a.deep", "outer › inner › deep case"),
                link("a.after", "outer › after inner"),
                link("a.top", "outside"),
            ]
        );
    }

    #[test]
    fn modifiers_and_conditional_calls_are_recognised() {
        let text = r#"
describe.serial("suite", () => {
  // r[verify a.skip]
  test.skip("skipped case", () => {});

  // r[verify a.cond]
  test.if(process.env.CI)("ci only", () => {});

  // r[verify a.cond-str]
  test.if(process.env.ENV === "ci")("ci with string", () => {});

  // r[verify a.fixme]
  test.fixme("playwright fixme", async ({ page }) => {});
});
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.skip", "suite › skipped case"),
                link("a.cond", "suite › ci only"),
                link("a.cond-str", "suite › ci with string"),
                link("a.fixme", "suite › playwright fixme"),
            ]
        );
    }

    #[test]
    fn multiline_test_and_describe_calls_are_recognised() {
        let text = r#"
test.describe(
  "multiline suite",
  () => {
    // r[verify a.multi]
    test(
      "multiline test",
      async () => {},
    );
  },
);
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(links, [link("a.multi", "multiline suite › multiline test")]);
    }

    #[test]
    fn several_markers_and_comments_may_sit_above_one_test() {
        let text = r#"
// r[verify a.one]
// r[verify a.two]
// plain comment
/* r[verify a.three] */
/*
 * r[verify a.four]
 */
test("shared", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.one", "shared"),
                link("a.two", "shared"),
                link("a.three", "shared"),
                link("a.four", "shared"),
            ]
        );
    }

    #[test]
    fn marker_above_nothing_blank_describe_or_non_test_fails() {
        let text = r#"// r[verify a.blank]

test("x", () => {});
// r[verify a.code]
const x = 1;
// r[verify a.desc]
describe("d", () => {});
// r[verify a.dyn]
test(`hello ${name}`, () => {});
// r[verify a.eof]
"#;
        let (links, findings) = scan_ts(text);
        assert!(links.is_empty());
        assert_eq!(findings.len(), 5, "{findings:?}");
        assert!(findings[0].contains("a blank line"), "{}", findings[0]);
        assert!(findings[1].contains("const x = 1;"), "{}", findings[1]);
        assert!(findings[2].contains("a describe block"), "{}", findings[2]);
        assert!(findings[3].contains("literal name"), "{}", findings[3]);
        assert!(
            findings[4].contains("the end of the file"),
            "{}",
            findings[4]
        );
    }

    #[test]
    fn marker_on_code_line_and_malformed_id_are_findings() {
        let text = r#"test("x", () => {}); // r[verify a.inline]
// r[verify Bad_Id]
test("y", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(links.is_empty());
        assert_eq!(
            findings,
            [
                "tests/sample.test.ts:1: `r[verify a.inline]` must sit on a line of its own above the test",
                "tests/sample.test.ts:2: malformed requirement id `Bad_Id` in `r[verify Bad_Id]`",
            ]
        );
    }

    #[test]
    fn marker_inside_strings_and_templates_is_ignored() {
        let text = r#"
const a = "// r[verify a.one]";
const b = `
// r[verify a.two]
`;
test("ok", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(links.is_empty());
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn escaped_quotes_and_parens_inside_test_title_do_not_break_tracking() {
        let text = r#"
describe("outer (v1)", () => {
  // r[verify a.quoted]
  test("says \"hi\" \n\r\t\\ \' \` \x (ok)", () => {});
  // r[verify a.not-mod]
  test.unknown("nope", () => {});
  // r[verify a.not-call-mod]
  test.foo(true)("nope", () => {});
  // r[verify a.iife]
  foo()("nope", () => {});
  // r[verify a.paren]
  (test)("nope", () => {});
});
// r[verify a.after]
test("after", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert_eq!(findings.len(), 4, "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.quoted", "outer (v1) › says \"hi\" \n\r\t\\ ' ` \\x (ok)"),
                link("a.after", "after"),
            ]
        );
    }
}
