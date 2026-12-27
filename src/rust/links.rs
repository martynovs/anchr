//! Links in Rust source: `r[verify <id>]` in a comment directly above a test fn, parsed with
//! `tree-sitter-rust`.

use std::path::Path;

use tree_sitter::{Node, Parser};

use super::target::{Located, locate};
use crate::finding::Finding;
use crate::id;
pub use crate::link::Link;
use crate::link::verify_marker;

/// Reads the links of one file, `file` relative to `root`. `attributes` are the paths of the
/// attributes that make a fn a test: `test`, `tokio::test`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-rust` grammar fails to load.
pub fn scan(
    root: &Path,
    file: &str,
    text: &str,
    attributes: &[String],
) -> (Vec<Link>, Vec<Finding>) {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("tree-sitter-rust grammar loads");
    let Some(tree) = parser.parse(text, None) else {
        return (Vec::new(), Vec::new());
    };

    let raw_lines: Vec<&str> = text.lines().collect();
    let mut scanner = Scanner {
        root,
        file,
        source: text,
        raw_lines,
        attributes,
        links: Vec::new(),
        findings: Vec::new(),
        located: None,
    };
    scanner.walk(tree.root_node());
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

struct Scanner<'a> {
    root: &'a Path,
    file: &'a str,
    source: &'a str,
    raw_lines: Vec<&'a str>,
    attributes: &'a [String],
    links: Vec<Link>,
    findings: Vec<Finding>,
    located: Option<Result<Located, String>>,
}

impl Scanner<'_> {
    fn walk(&mut self, node: Node<'_>) {
        match node.kind() {
            "line_comment" | "block_comment" => {
                self.visit_comment(node);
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

        // Walk forward through following siblings, collecting outer attributes and skipping
        // intervening comments, stopping on blank lines or the first non-attribute item.
        let mut attrs = Vec::new();
        let mut prev_end_row = comment.end_position().row;
        let mut sibling = comment.next_sibling();

        while let Some(node) = sibling {
            let start_row = node.start_position().row;
            if has_blank_line(&self.raw_lines, prev_end_row, start_row) {
                self.report_all(valid, "a blank line, not a test fn");
                return;
            }
            match node.kind() {
                "line_comment" | "block_comment" => {
                    prev_end_row = node.end_position().row;
                    sibling = node.next_sibling();
                }
                "attribute_item" => {
                    if let Some(path) = attribute_path(node, self.source) {
                        attrs.push(path);
                    }
                    prev_end_row = node.end_position().row;
                    sibling = node.next_sibling();
                }
                "function_item" => {
                    let name = node
                        .child_by_field_name("name")
                        .and_then(|n| n.utf8_text(self.source.as_bytes()).ok())
                        .unwrap_or("");
                    if attrs.iter().any(|a| self.attributes.contains(a)) {
                        self.link_fn(node, name, valid);
                    } else {
                        self.report_all(
                            valid,
                            &format!("fn `{name}`, which has no test attribute"),
                        );
                    }
                    return;
                }
                _ => {
                    let shown = first_line_preview(node, self.source);
                    self.report_all(valid, &format!("`{shown}`, not a test fn"));
                    return;
                }
            }
        }

        // No following sibling: check if there is a blank line after the comment before EOF,
        // otherwise report end of file.
        if has_blank_line(&self.raw_lines, prev_end_row, self.raw_lines.len()) {
            self.report_all(valid, "a blank line, not a test fn");
        } else {
            self.report_all(valid, "the end of the file, not a test fn");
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

    fn link_fn(&mut self, fn_node: Node<'_>, fn_name: &str, markers: Vec<(String, usize)>) {
        let located = self
            .located
            .get_or_insert_with(|| locate(self.root, Path::new(self.file)))
            .clone();
        let inline_mods = enclosing_modules(fn_node, self.source);
        for (id, line) in markers {
            match &located {
                Ok(found) => {
                    let mut path = found.modules.clone();
                    path.extend(inline_mods.iter().cloned());
                    path.push(fn_name.to_string());
                    self.links.push(Link::test(
                        id,
                        self.file,
                        line,
                        &found.binary,
                        path.join("::"),
                    ));
                }
                Err(message) => {
                    self.findings
                        .push(Finding::new(self.file, line, message.clone()));
                }
            }
        }
    }
}

/// Extracts `(id, 1-based line, is_own_line)` for every `r[verify <id>]` in a comment node.
fn comment_markers(
    comment: Node<'_>,
    source: &str,
    raw_lines: &[&str],
) -> Vec<(String, usize, bool)> {
    let Ok(text) = comment.utf8_text(source.as_bytes()) else {
        return Vec::new();
    };
    let start = comment.start_position();
    let end = comment.end_position();

    if comment.kind() == "line_comment" {
        let body = text
            .strip_prefix("//")
            .unwrap_or(text)
            .strip_prefix(['/', '!'])
            .unwrap_or_else(|| text.strip_prefix("//").unwrap_or(text))
            .trim();
        let Some(id) = verify_marker(body) else {
            return Vec::new();
        };
        let own_line = raw_lines
            .get(start.row)
            .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
        return vec![(id.to_string(), start.row + 1, own_line)];
    }

    // Block comment `/* ... */`
    let inner = text
        .strip_prefix("/*")
        .unwrap_or(text)
        .strip_suffix("*/")
        .unwrap_or(text);
    let mut out = Vec::new();
    for (offset, raw) in inner.split('\n').enumerate() {
        let row = start.row + offset;
        let cleaned = raw.trim().trim_start_matches(['*', '!']).trim();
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
    out
}

/// Whether there is any blank line strictly between `prev_end_row` and `next_start_row`.
fn has_blank_line(raw_lines: &[&str], prev_end_row: usize, next_start_row: usize) -> bool {
    if next_start_row <= prev_end_row + 1 {
        return false;
    }
    raw_lines
        .get(prev_end_row + 1..next_start_row.min(raw_lines.len()))
        .is_some_and(|slice| slice.iter().any(|l| l.trim().is_empty()))
}

/// Extracts the attribute path from an `attribute_item` node (e.g. `tokio::test` from
/// `#[tokio::test(flavor = "multi_thread")]`).
fn attribute_path(attr_item: Node<'_>, source: &str) -> Option<String> {
    let mut cursor = attr_item.walk();
    let attr = attr_item
        .children(&mut cursor)
        .find(|c| c.kind() == "attribute")?;
    let first = attr.named_child(0)?;
    match first.kind() {
        "identifier" | "scoped_identifier" => {
            first.utf8_text(source.as_bytes()).ok().map(str::to_string)
        }
        _ => None,
    }
}

/// The enclosing inline `mod <name> { ... }` names from outermost to innermost.
fn enclosing_modules(node: Node<'_>, source: &str) -> Vec<String> {
    let mut mods = Vec::new();
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() == "mod_item"
            && let Some(name) = parent
                .child_by_field_name("name")
                .and_then(|n| n.utf8_text(source.as_bytes()).ok())
        {
            mods.push(name.to_string());
        }
        current = parent.parent();
    }
    mods.reverse();
    mods
}

fn first_line_preview(node: Node<'_>, source: &str) -> String {
    let text = node.utf8_text(source.as_bytes()).unwrap_or("");
    let first_line = text.lines().next().unwrap_or("").trim();
    first_line.chars().take(60).collect()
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
    fn strings_c_strings_and_escaped_chars_do_not_confuse_the_ast() {
        let text = "mod m {\n    fn f() {\n        let s = \"}}}\";\n        let c = '\\'';\n        let cs = c\"// r[verify nope] }\";\n        let rcs = cr#\"// r[verify nope2] }\"#;\n    }\n    // r[verify a]\n    #[test]\n    fn t() {}\n}\n";
        let (links, findings) = scan_test(text);
        assert!(findings.is_empty(), "{findings:?}");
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
            ["tests/t.rs:1: `r[verify a]` is above `const S: &str = \"x\";`, not a test fn"]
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
