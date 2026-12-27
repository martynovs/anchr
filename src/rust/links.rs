//! Links in Rust source: `r[verify <id>]` in a comment directly above a test fn.

use std::path::Path;

use super::lex::{Line, lex};
use super::target::{Located, locate};
use crate::finding::Finding;
use crate::id;

/// A requirement a test proves, the test named as nextest names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    /// The file and line of the marker.
    pub file: String,
    pub line: usize,
    /// The test's binary id, the first part of nextest's name for it.
    pub binary: String,
    /// The test's module path and fn name, the rest of it.
    pub name: String,
}

/// Reads the links of one file, `file` relative to `root`. `attributes` are the paths of the
/// attributes that make a fn a test: `test`, `tokio::test`.
pub fn scan(
    root: &Path,
    file: &str,
    text: &str,
    attributes: &[String],
) -> (Vec<Link>, Vec<Finding>) {
    let mut scanner = Scanner {
        root,
        file,
        attributes,
        links: Vec::new(),
        findings: Vec::new(),
        pending: Vec::new(),
        names: Vec::new(),
        open_attribute: None,
        depth: 0,
        modules: Vec::new(),
        last_mod: None,
        located: None,
    };
    for (index, line) in lex(text).iter().enumerate() {
        scanner.line(index + 1, line);
    }
    scanner.flush("the end of the file, not a test fn");
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

struct Scanner<'a> {
    root: &'a Path,
    file: &'a str,
    attributes: &'a [String],
    links: Vec<Link>,
    findings: Vec<Finding>,
    /// The markers above the declaration the scan has not reached yet: id and line.
    pending: Vec<(String, usize)>,
    /// The paths of the attributes above the declaration.
    names: Vec<String>,
    /// An attribute that continues on the next line: its text so far and its open brackets.
    open_attribute: Option<(String, usize)>,
    depth: usize,
    /// The inline `mod` blocks the scan is in, each with the brace depth it opened at.
    modules: Vec<(String, usize)>,
    last_mod: Option<String>,
    located: Option<Result<Located, String>>,
}

impl Scanner<'_> {
    fn line(&mut self, number: usize, line: &Line) {
        for comment in &line.comments {
            if let Some(id) = verify_marker(comment) {
                self.marker(number, id, line.code.is_empty());
            }
        }
        if line.code.is_empty() {
            if line.comments.is_empty() && self.open_attribute.is_none() {
                self.flush("a blank line, not a test fn");
                self.names.clear();
            }
            return;
        }
        let rest = self.take_attributes(&line.code);
        if rest.is_empty() {
            return;
        }
        self.declaration(&rest);
        self.names.clear();
        self.track(&rest);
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

    /// Reports every pending marker as above `what`.
    fn flush(&mut self, what: &str) {
        for (id, line) in std::mem::take(&mut self.pending) {
            let message = format!("`r[verify {id}]` is above {what}");
            self.findings.push(Finding::new(self.file, line, message));
        }
    }

    /// Reads the attributes at the start of `code` and returns what follows them.
    fn take_attributes(&mut self, code: &str) -> String {
        let mut rest = code.to_string();
        loop {
            if self.open_attribute.is_none() && !rest.starts_with("#[") {
                return rest;
            }
            let (mut text, mut depth) = self.open_attribute.take().unwrap_or_default();
            let mut end = None;
            for (index, c) in rest.char_indices() {
                text.push(c);
                match c {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(index + 1);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(end) = end else {
                self.open_attribute = Some((text, depth));
                return String::new();
            };
            self.names.push(attribute_path(&text));
            rest = rest[end..].trim().to_string();
        }
    }

    fn declaration(&mut self, rest: &str) {
        if self.pending.is_empty() {
            return;
        }
        match fn_name(rest) {
            Some(name) if self.names.iter().any(|n| self.attributes.contains(n)) => {
                self.link(&name)
            }
            Some(name) => self.flush(&format!("fn `{name}`, which has no test attribute")),
            None => {
                let shown: String = rest.chars().take(60).collect();
                self.flush(&format!("`{shown}`, not a test fn"));
            }
        }
    }

    fn link(&mut self, name: &str) {
        let located = self
            .located
            .get_or_insert_with(|| locate(self.root, Path::new(self.file)))
            .clone();
        for (id, line) in std::mem::take(&mut self.pending) {
            match &located {
                Ok(found) => {
                    let mut path = found.modules.clone();
                    path.extend(self.modules.iter().map(|(module, _)| module.clone()));
                    path.push(name.to_string());
                    self.links.push(Link {
                        id,
                        file: self.file.to_string(),
                        line,
                        binary: found.binary.clone(),
                        name: path.join("::"),
                    });
                }
                Err(message) => self
                    .findings
                    .push(Finding::new(self.file, line, message.clone())),
            }
        }
    }

    /// Follows the braces of a code line, and with them the inline modules the scan is in.
    fn track(&mut self, code: &str) {
        let spaced = code
            .replace('{', " { ")
            .replace('}', " } ")
            .replace(';', " ; ");
        let mut previous = "";
        for token in spaced.split_whitespace() {
            match token {
                "{" => {
                    self.depth += 1;
                    if let Some(module) = self.last_mod.take() {
                        self.modules.push((module, self.depth));
                    }
                }
                "}" => {
                    if self.modules.last().is_some_and(|(_, at)| *at == self.depth) {
                        self.modules.pop();
                    }
                    self.depth = self.depth.saturating_sub(1);
                }
                ";" => self.last_mod = None,
                _ if previous == "mod" => self.last_mod = Some(token.to_string()),
                _ => {}
            }
            previous = token;
        }
    }
}

/// The id of a comment that is exactly `r[verify <id>]`.
fn verify_marker(comment: &str) -> Option<&str> {
    comment.strip_prefix("r[verify ")?.strip_suffix(']')
}

/// `tokio::test` of `#[tokio::test(flavor = "multi_thread")]`.
fn attribute_path(text: &str) -> String {
    let inner = text.strip_prefix("#[").unwrap_or(text);
    inner
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == ':' || *c == '_')
        .collect()
}

/// The name of the fn a declaration line opens, after its visibility and qualifiers.
fn fn_name(declaration: &str) -> Option<String> {
    let mut words = declaration.split_whitespace();
    while let Some(word) = words.next() {
        match word {
            "fn" => {
                let name: String = words
                    .next()?
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                return (!name.is_empty()).then_some(name);
            }
            "async" | "unsafe" | "const" | "extern" | "\"\"" => {}
            _ if word.starts_with("pub") => {
                if word.contains('(') && !word.contains(')') {
                    words.by_ref().find(|w| w.contains(')'));
                }
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn defaults() -> Vec<String> {
        vec!["test".into(), "tokio::test".into()]
    }

    /// Scans `text` as `tests/t.rs` of package `p`, an integration test target `p::t`.
    fn scan_test(text: &str) -> (Vec<(String, String)>, Vec<String>) {
        scan_at("tests/t.rs", text, &defaults())
    }

    fn scan_at(
        file: &str,
        text: &str,
        attributes: &[String],
    ) -> (Vec<(String, String)>, Vec<String>) {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"p\"\n").unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::create_dir_all(dir.path().join("tests")).unwrap();
        fs::write(dir.path().join("src/lib.rs"), "mod inner;\n").unwrap();
        fs::write(dir.path().join(file), text).unwrap();
        let (links, findings) = scan(dir.path(), file, text, attributes);
        (
            links
                .into_iter()
                .map(|l| (l.id, format!("{} {}", l.binary, l.name)))
                .collect(),
            findings.iter().map(ToString::to_string).collect(),
        )
    }

    fn link(id: &str, test: &str) -> (String, String) {
        (id.to_string(), test.to_string())
    }

    #[test]
    fn marker_above_a_test_names_it_as_nextest_does() {
        let (links, findings) = scan_test("// r[verify a.b]\n#[test]\nfn case() {}\n");
        assert_eq!(links, [link("a.b", "p::t case")]);
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn link_records_the_line_of_its_marker() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"p\"\n").unwrap();
        fs::create_dir_all(dir.path().join("tests")).unwrap();
        let text = "\n\n// r[verify a.b]\n#[test]\nfn case() {}\n";
        fs::write(dir.path().join("tests/t.rs"), text).unwrap();
        let (links, _) = scan(dir.path(), "tests/t.rs", text, &defaults());
        assert_eq!((links[0].file.as_str(), links[0].line), ("tests/t.rs", 3));
    }

    #[test]
    fn several_markers_comments_and_attributes_may_sit_between() {
        let text = "// r[verify a]\n// r[verify b]\n/// Doc.\n// plain\n#[test]\n#[ignore]\nfn case() {}\n";
        let (links, findings) = scan_test(text);
        assert_eq!(links, [link("a", "p::t case"), link("b", "p::t case")]);
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn any_comment_form_is_a_marker() {
        let text = "/// r[verify a]\n#[test]\nfn one() {}\n/* r[verify b] */\n#[test]\nfn two() {}\n/*\n * r[verify c]\n */\n#[test]\nfn three() {}\n";
        let (links, _) = scan_test(text);
        assert_eq!(
            links,
            [
                link("a", "p::t one"),
                link("b", "p::t two"),
                link("c", "p::t three")
            ]
        );
    }

    #[test]
    fn async_pub_and_tokio_tests_count() {
        let text = "// r[verify a]\n#[tokio::test(\n    flavor = \"multi_thread\"\n)]\npub async fn one() {}\n// r[verify b]\n#[tokio::test]\npub(crate) async fn two() {}\n// r[verify c]\n#[test] fn three() {}\n";
        let (links, findings) = scan_test(text);
        assert_eq!(
            links,
            [
                link("a", "p::t one"),
                link("b", "p::t two"),
                link("c", "p::t three")
            ]
        );
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn inline_modules_join_the_name_and_end_with_their_brace() {
        let text = "mod outer {\n    mod inner {\n        // r[verify a]\n        #[test]\n        fn deep() {}\n    }\n    // r[verify b]\n    #[test]\n    fn mid() {}\n}\n// r[verify c]\n#[test]\nfn top() {}\n";
        let (links, _) = scan_test(text);
        assert_eq!(
            links,
            [
                link("a", "p::t outer::inner::deep"),
                link("b", "p::t outer::mid"),
                link("c", "p::t top")
            ]
        );
    }

    #[test]
    fn braces_in_strings_and_chars_do_not_move_the_module() {
        let text = "mod m {\n    fn f() { let s = \"}}}\"; let c = '}'; }\n    // r[verify a]\n    #[test]\n    fn t() {}\n}\n";
        let (links, _) = scan_test(text);
        assert_eq!(links, [link("a", "p::t m::t")]);
    }

    #[test]
    fn unit_test_of_a_library_is_named_by_its_package_and_modules() {
        let (links, _) = scan_at(
            "src/inner.rs",
            "#[cfg(test)]\nmod tests {\n    // r[verify a]\n    #[test]\n    fn unit() {}\n}\n",
            &defaults(),
        );
        assert_eq!(links, [link("a", "p inner::tests::unit")]);
    }

    #[test]
    fn configured_attributes_decide_what_a_test_is() {
        let text = "// r[verify a]\n#[quint_run(model = \"m\")]\n#[ignore]\nfn replay() {}\n";
        let custom = vec!["test".to_string(), "quint_run".to_string()];
        assert_eq!(
            scan_at("tests/t.rs", text, &custom).0,
            [link("a", "p::t replay")]
        );
        let (links, findings) = scan_test(text);
        assert!(links.is_empty());
        assert_eq!(findings.len(), 1, "{findings:?}");
    }

    #[test]
    fn marker_above_a_blank_line_is_a_finding() {
        let (links, findings) = scan_test("// r[verify a]\n\n#[test]\nfn case() {}\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:1: `r[verify a]` is above a blank line, not a test fn"]
        );
    }

    #[test]
    fn marker_at_the_end_of_the_file_is_a_finding() {
        let (_, findings) = scan_test("fn x() {}\n// r[verify a]\n");
        assert_eq!(
            findings,
            ["tests/t.rs:2: `r[verify a]` is above the end of the file, not a test fn"]
        );
    }

    #[test]
    fn marker_above_a_string_literal_is_a_finding() {
        let (links, findings) = scan_test("// r[verify a]\nconst S: &str = \"x\";\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:1: `r[verify a]` is above `const S: &str = \"\";`, not a test fn"]
        );
    }

    #[test]
    fn marker_above_a_macro_invocation_is_a_finding() {
        let (links, findings) = scan_test("// r[verify a]\nnamed_cases! {\n    one,\n}\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:1: `r[verify a]` is above `named_cases! {`, not a test fn"]
        );
    }

    #[test]
    fn marker_above_a_fn_that_is_no_test_is_a_finding() {
        let (links, findings) = scan_test("// r[verify a]\n#[inline]\nfn helper() {}\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:1: `r[verify a]` is above fn `helper`, which has no test attribute"]
        );
    }

    #[test]
    fn marker_on_a_code_line_is_a_finding() {
        let (links, findings) = scan_test("#[test]\nfn case() {} // r[verify a]\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:2: `r[verify a]` must sit on a line of its own above the test"]
        );
    }

    #[test]
    fn marker_in_a_string_literal_is_not_a_marker() {
        let text = "const S: &str = \"// r[verify a]\";\nconst R: &str = r#\"\n// r[verify b]\n\"#;\n#[test]\nfn case() {}\n";
        let (links, findings) = scan_test(text);
        assert!(links.is_empty());
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn malformed_id_is_a_finding() {
        let (links, findings) = scan_test("// r[verify Not_An_Id]\n#[test]\nfn case() {}\n");
        assert!(links.is_empty());
        assert_eq!(
            findings,
            ["tests/t.rs:1: malformed requirement id `Not_An_Id` in `r[verify Not_An_Id]`"]
        );
    }

    #[test]
    fn restricted_visibility_and_extern_qualifiers_do_not_hide_the_fn() {
        let text = "// r[verify a]\n#[test]\npub(in crate::m) fn one() {}\n// r[verify b]\n#[test]\npub unsafe extern \"C\" fn two() {}\n";
        let (links, findings) = scan_test(text);
        assert_eq!(links, [link("a", "p::t one"), link("b", "p::t two")]);
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn file_in_no_target_is_a_finding_only_when_it_holds_a_marker() {
        let no_marker = scan_at("src/stray.rs", "#[test]\nfn case() {}\n", &defaults());
        assert!(no_marker.1.is_empty());
        let marked = scan_at(
            "src/stray.rs",
            "// r[verify a]\n#[test]\nfn case() {}\n",
            &defaults(),
        );
        assert!(marked.0.is_empty());
        assert_eq!(marked.1.len(), 1, "{:?}", marked.1);
        assert!(
            marked.1[0].starts_with("src/stray.rs:1: "),
            "{}",
            marked.1[0]
        );
    }
}
