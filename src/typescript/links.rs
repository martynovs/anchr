//! Links in TypeScript source: `// r[verify <id>]` directly above a `bun test` or Playwright
//! test case, including cases inside nested `describe` blocks.

use super::lex::{Line, lex};
use crate::finding::Finding;
use crate::id;
use crate::link::{Link, verify_marker};

/// Reads the links of one TypeScript file, `file` relative to the project root.
pub fn scan(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let mut scanner = Scanner {
        file,
        links: Vec::new(),
        findings: Vec::new(),
        pending: Vec::new(),
        open_call: None,
        paren_depth: 0,
        describes: Vec::new(),
    };
    for (index, line) in lex(text).iter().enumerate() {
        scanner.line(index + 1, line);
    }
    scanner.flush("the end of the file, not a test");
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallKind {
    Test,
    Describe,
}

struct OpenCall {
    kind: CallKind,
    /// The paren depth of the argument list `(` that opened this call.
    open_depth: usize,
}

struct Scanner<'a> {
    file: &'a str,
    links: Vec<Link>,
    findings: Vec<Finding>,
    /// Pending `r[verify <id>]` markers above the next declaration: (id, line).
    pending: Vec<(String, usize)>,
    /// A `test(` or `describe(` whose string title has not appeared yet (multiline call).
    open_call: Option<OpenCall>,
    paren_depth: usize,
    /// Enclosing `describe` blocks: (title, paren depth at which its argument list opened).
    describes: Vec<(String, usize)>,
}

impl Scanner<'_> {
    fn line(&mut self, number: usize, line: &Line) {
        for comment in &line.comments {
            if let Some(id) = verify_marker(comment) {
                self.marker(number, id, line.code.is_empty());
            }
        }
        if line.code.is_empty() {
            if line.comments.is_empty() && self.open_call.is_none() {
                self.flush("a blank line, not a test");
            }
            return;
        }

        let mut push_describe: Option<(String, usize)> = None;

        if let Some(open) = self.open_call.take() {
            match parse_string_literal(&line.code) {
                Some(title) => match open.kind {
                    CallKind::Test => self.emit_test(&title),
                    CallKind::Describe => {
                        self.describes.push((title, open.open_depth));
                    }
                },
                None => {
                    if open.kind == CallKind::Test {
                        let shown: String = line.code.chars().take(60).collect();
                        self.flush(&format!("`{shown}`, not a test with a literal name"));
                    }
                }
            }
            self.track(&line.skeleton, None);
            return;
        }

        if let Some((kind, after_open_paren, open_paren_skel_idx)) =
            parse_call_head(&line.code, &line.skeleton)
        {
            let trimmed_arg = after_open_paren.trim_start();
            if kind == CallKind::Describe && !self.pending.is_empty() {
                self.flush("a describe block, not a test");
            }
            if trimmed_arg.is_empty() {
                // Multiline call: title is on a following line.
                let depth_at_open = self.depth_at(&line.skeleton, open_paren_skel_idx);
                self.open_call = Some(OpenCall {
                    kind,
                    open_depth: depth_at_open,
                });
            } else if let Some(title) = parse_string_literal(trimmed_arg) {
                match kind {
                    CallKind::Test => self.emit_test(&title),
                    CallKind::Describe => {
                        push_describe = Some((title, open_paren_skel_idx));
                    }
                }
            } else if kind == CallKind::Test {
                let shown: String = line.code.chars().take(60).collect();
                self.flush(&format!("`{shown}`, not a test with a literal name"));
            }
        } else if !self.pending.is_empty() {
            let shown: String = line.code.chars().take(60).collect();
            self.flush(&format!("`{shown}`, not a test"));
        }

        self.track(&line.skeleton, push_describe);
    }

    fn marker(&mut self, number: usize, id: &str, own_line: bool) {
        let message = if !own_line {
            format!("`r[verify {id}]` must sit on a line of its own above the test")
        } else if !id::is_valid(id) {
            format!("malformed requirement id `{id}` in `r[verify {id}]`")
        } else {
            self.pending.push((id.to_string(), number));
            return;
        };
        self.findings.push(Finding::new(self.file, number, message));
    }

    fn flush(&mut self, what: &str) {
        for (id, line) in std::mem::take(&mut self.pending) {
            let message = format!("`r[verify {id}]` is above {what}");
            self.findings.push(Finding::new(self.file, line, message));
        }
    }

    fn emit_test(&mut self, title: &str) {
        let mut parts: Vec<&str> = self.describes.iter().map(|(t, _)| t.as_str()).collect();
        parts.push(title);
        let full_name = parts.join(" › ");
        for (id, line) in std::mem::take(&mut self.pending) {
            self.links
                .push(Link::path_test(id, self.file, line, self.file, &full_name));
        }
    }

    /// Computes what `self.paren_depth` will be right after the `(` at byte index `target` in
    /// `skeleton`.
    fn depth_at(&self, skeleton: &str, target: usize) -> usize {
        let mut depth = self.paren_depth;
        for (idx, c) in skeleton.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if idx == target {
                return depth;
            }
        }
        depth
    }

    fn track(&mut self, skeleton: &str, push_describe: Option<(String, usize)>) {
        let mut to_push = push_describe;
        for (idx, c) in skeleton.char_indices() {
            match c {
                '(' => {
                    self.paren_depth += 1;
                    if let Some((title, target)) = &to_push
                        && *target == idx
                    {
                        self.describes.push((title.clone(), self.paren_depth));
                        to_push = None;
                    }
                }
                ')' => {
                    while self
                        .describes
                        .last()
                        .is_some_and(|(_, at)| *at == self.paren_depth)
                    {
                        self.describes.pop();
                    }
                    self.paren_depth = self.paren_depth.saturating_sub(1);
                }
                _ => {}
            }
        }
    }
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

/// Parses the start of a `test(...)`, `it(...)`, `describe(...)`, or `test.describe(...)` call
/// (with optional modifiers). Returns `(kind, rest_of_code_after_open_paren, open_paren_byte_index_in_skeleton)`.
fn parse_call_head<'a>(code: &'a str, skeleton: &str) -> Option<(CallKind, &'a str, usize)> {
    let (head, mut rest_code, mut skel_pos) = take_ident(code, 0)?;
    let mut kind = match head {
        "test" | "it" => CallKind::Test,
        "describe" => CallKind::Describe,
        _ => return None,
    };

    // Advance past any `.modifier` or `.if(...)` chains.
    let mut is_first_after_test = head == "test";
    loop {
        let trimmed_ws = rest_code.len() - rest_code.trim_start().len();
        rest_code = &rest_code[trimmed_ws..];
        skel_pos += trimmed_ws;

        if let Some(after_dot) = rest_code.strip_prefix('.') {
            skel_pos += 1;
            let (member, after_member, new_skel_pos) = take_ident(after_dot, skel_pos)?;
            rest_code = after_member;
            skel_pos = new_skel_pos;

            if is_first_after_test && member == "describe" {
                kind = CallKind::Describe;
                is_first_after_test = false;
                continue;
            }
            is_first_after_test = false;

            if CALL_MODIFIERS.contains(&member) {
                let ws = rest_code.len() - rest_code.trim_start().len();
                rest_code = &rest_code[ws..];
                skel_pos += ws;
                let (after_args, consumed_skel) =
                    skip_balanced_parens(rest_code, &skeleton[skel_pos..])?;
                rest_code = after_args;
                skel_pos += consumed_skel;
                continue;
            }

            let allowed = match kind {
                CallKind::Test => TEST_MODIFIERS,
                CallKind::Describe => DESCRIBE_MODIFIERS,
            };
            if allowed.contains(&member) {
                continue;
            }
            return None;
        }
        break;
    }

    let rest_after_paren = rest_code.strip_prefix('(')?;
    // Verify `skeleton` has `(` at `skel_pos` (or find it if string literals shifted offsets inside `.if(...)`).
    if skeleton.as_bytes().get(skel_pos) != Some(&b'(') {
        return None;
    }
    Some((kind, rest_after_paren, skel_pos))
}

fn take_ident(s: &str, skel_pos: usize) -> Option<(&str, &str, usize)> {
    let end = s
        .char_indices()
        .take_while(|&(i, c)| {
            if i == 0 {
                c.is_ascii_alphabetic() || c == '_' || c == '$'
            } else {
                c.is_ascii_alphanumeric() || c == '_' || c == '$'
            }
        })
        .last()
        .map(|(i, c)| i + c.len_utf8())?;
    Some((&s[..end], &s[end..], skel_pos + end))
}

/// Skips a balanced `(...)` group in both `code` and `skeleton`.
fn skip_balanced_parens<'a>(code: &'a str, skeleton: &str) -> Option<(&'a str, usize)> {
    if !code.starts_with('(') || !skeleton.starts_with('(') {
        return None;
    }
    // Find closing `)` in `code` respecting string literals.
    let mut depth = 0_usize;
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let mut code_end = None;
    for (i, c) in code.char_indices() {
        if let Some(q) = in_quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                in_quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => in_quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    code_end = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let code_end = code_end?;

    // Find matching closing `)` in `skeleton` (strings are already empty).
    let mut sdepth = 0_usize;
    let mut skel_end = None;
    for (i, c) in skeleton.char_indices() {
        match c {
            '(' => sdepth += 1,
            ')' => {
                sdepth -= 1;
                if sdepth == 0 {
                    skel_end = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    Some((&code[code_end..], skel_end?))
}

/// Parses a static string literal (`"..."`, `'...'`, or `` `...` `` without `${`) at the start of
/// `s`, returning the unescaped string content.
fn parse_string_literal(s: &str) -> Option<String> {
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
        } else if quote == '`' && c == '$' && chars.clone().next() == Some('{') {
            // Dynamic template literal — cannot know static test name.
            return None;
        } else {
            out.push(c);
        }
    }
    None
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
  test("says \"hi\" (ok)", () => {});
});
// r[verify a.after]
test("after", () => {});
"#;
        let (links, findings) = scan_ts(text);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            links,
            [
                link("a.quoted", "outer (v1) › says \"hi\" (ok)"),
                link("a.after", "after"),
            ]
        );
    }
}
