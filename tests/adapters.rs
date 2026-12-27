//! Tests for every source adapter (`rust`, `csharp`, `typescript`/JS, `quint`, `typespec`,
//! `tla`, `shell`).

use std::fs;
use std::path::Path;

use anchr::adapters::{csharp, likec4, quint, rust, shell, tla, typescript, typespec};
use anchr::config::Adapter;
use anchr::link::Link;
use tempfile::TempDir;

// --- Rust links ---

fn rust_defaults() -> Vec<String> {
    vec!["test".into(), "tokio::test".into()]
}

fn scan_rust(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    scan_rust_at("tests/t.rs", text, &rust_defaults())
}

fn scan_rust_at(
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
    let (links, findings) = rust::scan(dir.path(), file, text, attributes);
    (
        links
            .into_iter()
            .map(|l| (l.id, format!("{} {}", l.binary, l.name)))
            .collect(),
        findings.iter().map(ToString::to_string).collect(),
    )
}

fn rlink(id: &str, test: &str) -> (String, String) {
    (id.to_string(), test.to_string())
}

// r[verify adapter.rust.links]
#[test]
fn rust_marker_above_a_test_names_it_as_nextest_does() {
    let (links, findings) = scan_rust("// r[verify a.b]\n#[test]\nfn case() {}\n");
    assert_eq!(links, [rlink("a.b", "p::t case")]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn rust_link_records_the_line_of_its_marker() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"p\"\n").unwrap();
    fs::create_dir_all(dir.path().join("tests")).unwrap();
    let text = "\n\n// r[verify a.b]\n#[test]\nfn case() {}\n";
    fs::write(dir.path().join("tests/t.rs"), text).unwrap();
    let (links, _) = rust::scan(dir.path(), "tests/t.rs", text, &rust_defaults());
    assert_eq!((links[0].file.as_str(), links[0].line), ("tests/t.rs", 3));
}

#[test]
fn rust_several_markers_comments_and_attributes_may_sit_between() {
    let text =
        "// r[verify a]\n// r[verify b]\n/// Doc.\n// plain\n#[test]\n#[ignore]\nfn case() {}\n";
    let (links, findings) = scan_rust(text);
    assert_eq!(links, [rlink("a", "p::t case"), rlink("b", "p::t case")]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn rust_any_comment_form_is_a_marker() {
    let text = "/// r[verify a]\n#[test]\nfn one() {}\n/* r[verify b] */\n#[test]\nfn two() {}\n/*\n * r[verify c]\n */\n#[test]\nfn three() {}\n";
    let (links, _) = scan_rust(text);
    assert_eq!(
        links,
        [
            rlink("a", "p::t one"),
            rlink("b", "p::t two"),
            rlink("c", "p::t three")
        ]
    );
}

#[test]
fn rust_async_pub_and_tokio_tests_count() {
    let text = "// r[verify a]\n#[tokio::test(\n    flavor = \"multi_thread\"\n)]\npub async fn one() {}\n// r[verify b]\n#[tokio::test]\npub(crate) async fn two() {}\n// r[verify c]\n#[test] fn three() {}\n";
    let (links, findings) = scan_rust(text);
    assert_eq!(
        links,
        [
            rlink("a", "p::t one"),
            rlink("b", "p::t two"),
            rlink("c", "p::t three")
        ]
    );
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn rust_inline_modules_join_the_name_and_end_with_their_brace() {
    let text = "mod outer {\n    mod inner {\n        // r[verify a]\n        #[test]\n        fn deep() {}\n    }\n    // r[verify b]\n    #[test]\n    fn mid() {}\n}\n// r[verify c]\n#[test]\nfn top() {}\n";
    let (links, _) = scan_rust(text);
    assert_eq!(
        links,
        [
            rlink("a", "p::t outer::inner::deep"),
            rlink("b", "p::t outer::mid"),
            rlink("c", "p::t top")
        ]
    );
}

#[test]
fn rust_strings_c_strings_and_escaped_chars_do_not_confuse_the_ast() {
    let text = "mod m {\n    fn f() {\n        let s = \"}}}\";\n        let c = '\\'';\n        let cs = c\"// r[verify nope] }\";\n        let rcs = cr#\"// r[verify nope2] }\"#;\n    }\n    // r[verify a]\n    #[test]\n    fn t() {}\n}\n";
    let (links, findings) = scan_rust(text);
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(links, [rlink("a", "p::t m::t")]);
}

#[test]
fn rust_unit_test_of_a_library_is_named_by_its_package_and_modules() {
    let (links, _) = scan_rust_at(
        "src/inner.rs",
        "#[cfg(test)]\nmod tests {\n    // r[verify a]\n    #[test]\n    fn unit() {}\n}\n",
        &rust_defaults(),
    );
    assert_eq!(links, [rlink("a", "p inner::tests::unit")]);
}

#[test]
fn rust_configured_attributes_decide_what_a_test_is() {
    let text = "// r[verify a]\n#[quint_run(model = \"m\")]\n#[ignore]\nfn replay() {}\n";
    let custom = vec!["test".to_string(), "quint_run".to_string()];
    assert_eq!(
        scan_rust_at("tests/t.rs", text, &custom).0,
        [rlink("a", "p::t replay")]
    );
    let (links, findings) = scan_rust(text);
    assert!(links.is_empty());
    assert_eq!(findings.len(), 1, "{findings:?}");
}

#[test]
fn rust_marker_above_blank_eof_const_macro_or_non_test_fails() {
    let (links, findings) = scan_rust("// r[verify a]\n\n#[test]\nfn case() {}\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:1: `r[verify a]` is above a blank line, not a test fn"]
    );

    let (_, findings) = scan_rust("fn x() {}\n// r[verify a]\n");
    assert_eq!(
        findings,
        ["tests/t.rs:2: `r[verify a]` is above the end of the file, not a test fn"]
    );

    let (links, findings) = scan_rust("// r[verify a]\nconst S: &str = \"x\";\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:1: `r[verify a]` is above `const S: &str = \"x\";`, not a test fn"]
    );

    let (links, findings) = scan_rust("// r[verify a]\nnamed_cases! {\n    one,\n}\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:1: `r[verify a]` is above `named_cases! {`, not a test fn"]
    );

    let (links, findings) = scan_rust("// r[verify a]\n#[inline]\nfn helper() {}\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:1: `r[verify a]` is above fn `helper`, which has no test attribute"]
    );
}

#[test]
fn rust_marker_on_code_line_in_string_or_malformed_id() {
    let (links, findings) = scan_rust("#[test]\nfn case() {} // r[verify a]\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:2: `r[verify a]` must sit on a line of its own above the test"]
    );

    let text = "const S: &str = \"// r[verify a]\";\nconst R: &str = r#\"\n// r[verify b]\n\"#;\n#[test]\nfn case() {}\n";
    let (links, findings) = scan_rust(text);
    assert!(links.is_empty());
    assert!(findings.is_empty(), "{findings:?}");

    let (links, findings) = scan_rust("// r[verify Not_An_Id]\n#[test]\nfn case() {}\n");
    assert!(links.is_empty());
    assert_eq!(
        findings,
        ["tests/t.rs:1: malformed requirement id `Not_An_Id` in `r[verify Not_An_Id]`"]
    );
}

#[test]
fn rust_restricted_visibility_and_stray_file() {
    let text = "// r[verify a]\n#[test]\npub(in crate::m) fn one() {}\n// r[verify b]\n#[test]\npub unsafe extern \"C\" fn two() {}\n";
    let (links, findings) = scan_rust(text);
    assert_eq!(links, [rlink("a", "p::t one"), rlink("b", "p::t two")]);
    assert!(findings.is_empty(), "{findings:?}");

    let no_marker = scan_rust_at("src/stray.rs", "#[test]\nfn case() {}\n", &rust_defaults());
    assert!(no_marker.1.is_empty());
    let marked = scan_rust_at(
        "src/stray.rs",
        "// r[verify a]\n#[test]\nfn case() {}\n",
        &rust_defaults(),
    );
    assert!(marked.0.is_empty());
    assert_eq!(marked.1.len(), 1, "{:?}", marked.1);
    assert!(
        marked.1[0].starts_with("src/stray.rs:1: "),
        "{}",
        marked.1[0]
    );
}

// --- Rust Cargo target resolution ---

fn rust_project(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, content) in files {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }
    dir
}

fn at(dir: &TempDir, file: &str) -> Result<(String, String), String> {
    rust::locate(dir.path(), Path::new(file)).map(|l| (l.binary, l.modules.join("::")))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches `at(...)` return type in assertions"
)]
fn pair(binary: &str, modules: &str) -> Result<(String, String), String> {
    Ok((binary.to_string(), modules.to_string()))
}

const DECLARED: &str = "[package]\nname = \"p\"\nautotests = false\n\n[[test]]\nname = \"integration\"\npath = \"tests/main.rs\"\n";

// r[verify adapter.rust.targets]
#[test]
fn rust_target_declared_and_library_and_binaries() {
    let dir = rust_project(&[
        ("Cargo.toml", DECLARED),
        ("tests/main.rs", "mod probe;\nmod sub;\n"),
        ("tests/probe.rs", ""),
        ("tests/sub/mod.rs", "mod leaf;\n"),
        ("tests/sub/leaf.rs", ""),
    ]);
    assert_eq!(at(&dir, "tests/main.rs"), pair("p::integration", ""));
    assert_eq!(at(&dir, "tests/probe.rs"), pair("p::integration", "probe"));
    assert_eq!(at(&dir, "tests/sub/mod.rs"), pair("p::integration", "sub"));
    assert_eq!(
        at(&dir, "tests/sub/leaf.rs"),
        pair("p::integration", "sub::leaf")
    );

    let dir = rust_project(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/lib.rs", "mod a;\n"),
        ("src/a.rs", "mod b;\n"),
        ("src/a/b.rs", ""),
    ]);
    assert_eq!(at(&dir, "src/lib.rs"), pair("p", ""));
    assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));
    assert_eq!(at(&dir, "src/a/b.rs"), pair("p", "a::b"));

    let dir = rust_project(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/main.rs", "mod x;\n"),
        ("src/x.rs", ""),
        ("src/bin/tool.rs", ""),
        ("src/bin/multi/main.rs", "mod y;\n"),
        ("src/bin/multi/y.rs", ""),
    ]);
    assert_eq!(at(&dir, "src/main.rs"), pair("p::bin/p", ""));
    assert_eq!(at(&dir, "src/x.rs"), pair("p::bin/p", "x"));
    assert_eq!(at(&dir, "src/bin/tool.rs"), pair("p::bin/tool", ""));
    assert_eq!(at(&dir, "src/bin/multi/y.rs"), pair("p::bin/multi", "y"));
}

#[test]
fn rust_target_precedence_discovery_and_errors() {
    let dir = rust_project(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/lib.rs", "mod a;\n"),
        ("src/main.rs", "mod a;\n"),
        ("src/a.rs", ""),
    ]);
    assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));

    let dir = rust_project(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("tests/one.rs", "mod helper;\n"),
        ("tests/helper.rs", ""),
        ("tests/two/main.rs", "mod deep;\n"),
        ("tests/two/deep.rs", ""),
    ]);
    assert_eq!(at(&dir, "tests/one.rs"), pair("p::one", ""));
    assert_eq!(at(&dir, "tests/two/main.rs"), pair("p::two", ""));
    assert_eq!(at(&dir, "tests/two/deep.rs"), pair("p::two", "deep"));

    let dir = rust_project(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/x\"]\n"),
        ("crates/x/Cargo.toml", "[package]\nname = \"x\"\n"),
        ("crates/x/src/lib.rs", "mod m;\n"),
        ("crates/x/src/m.rs", ""),
    ]);
    assert_eq!(at(&dir, "crates/x/src/m.rs"), pair("x", "m"));

    let dir = rust_project(&[
        ("Cargo.toml", DECLARED),
        ("tests/main.rs", "mod probe;\n"),
        ("tests/stray.rs", ""),
    ]);
    let err = at(&dir, "tests/stray.rs").unwrap_err();
    assert!(err.contains("stray") && err.contains("declares"), "{err}");

    let dir = rust_project(&[("src/lib.rs", "")]);
    assert!(at(&dir, "src/lib.rs").unwrap_err().contains("Cargo.toml"));

    let dir = rust_project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"p\"\nautobins = false\n\n[lib]\npath = \"src/core.rs\"\n\n[[bin]]\nname = \"p\"\n\n[[bin]]\nname = \"tool\"\npath = \"src/tool/main.rs\"\n",
        ),
        ("src/core.rs", "mod a;\n"),
        ("src/a.rs", ""),
        ("src/main.rs", ""),
        ("src/tool/main.rs", "mod b;\n"),
        ("src/tool/b.rs", ""),
        ("src/bin/ignored.rs", ""),
    ]);
    assert_eq!(at(&dir, "src/core.rs"), pair("p", ""));
    assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));
    assert_eq!(at(&dir, "src/main.rs"), pair("p::bin/p", ""));
    assert_eq!(at(&dir, "src/tool/b.rs"), pair("p::bin/tool", "b"));
    let _ = at(&dir, "src/bin/ignored.rs").unwrap_err();

    let dir = rust_project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"p\"\nautotests = false\n\n[[test]]\nname = \"named\"\n",
        ),
        ("tests/named.rs", "mod x;\n"),
        ("tests/x.rs", ""),
        ("tests/other.rs", ""),
    ]);
    assert_eq!(at(&dir, "tests/named.rs"), pair("p::named", ""));
    assert_eq!(at(&dir, "tests/x.rs"), pair("p::named", "x"));
    let _ = at(&dir, "tests/other.rs").unwrap_err();

    let dir = rust_project(&[
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("tests/one.rs", "mod helpers;\n"),
        ("tests/helpers/mod.rs", ""),
        ("tests/notes.txt", ""),
    ]);
    assert_eq!(at(&dir, "tests/helpers/mod.rs"), pair("p::one", "helpers"));
    let _ = at(&dir, "tests/notes.txt").unwrap_err();

    let dir = rust_project(&[
        ("Cargo.toml", DECLARED),
        ("tests/main.rs", "// mod probe;\nlet s = \"mod probe;\";\n"),
        ("tests/probe.rs", ""),
    ]);
    let _ = at(&dir, "tests/probe.rs").unwrap_err();
}

// --- C# ---

// r[verify adapter.csharp.links]
#[test]
fn csharp_links_xunit_nunit_nested_types_and_namespaces() {
    let attrs = Adapter::CSharp.default_attributes();
    let file_scoped = r"
namespace Ledger.Xunit;

public class AccountTests
{
    // r[verify cs.fact]
    /// Summary doc.
    [Fact]
    public void KeepsBalance() {}

    // r[verify cs.theory]
    /* r[verify cs.theory-two] */
    [Xunit.Theory]
    [InlineData(1)]
    public void ChecksPositive(int n) {}

    // r[verify cs.attr-suffix]
    [NUnit.Framework.TestAttribute]
    public void NunitExplicit() {}

    public class Nested
    {
        // r[verify cs.nested]
        [TestCase(1)]
        public void DeepCase(int n) {}
    }
}
";
    let (links, findings) = csharp::scan("dotnet/AccountTests.cs", file_scoped, &attrs);
    assert!(findings.is_empty(), "{findings:?}");
    let pairs: Vec<(String, String, String)> = links
        .into_iter()
        .map(|l| (l.id, l.binary, l.name))
        .collect();
    assert_eq!(
        pairs,
        [
            (
                "cs.fact".into(),
                "Ledger.Xunit.AccountTests".into(),
                "KeepsBalance".into()
            ),
            (
                "cs.theory".into(),
                "Ledger.Xunit.AccountTests".into(),
                "ChecksPositive".into()
            ),
            (
                "cs.theory-two".into(),
                "Ledger.Xunit.AccountTests".into(),
                "ChecksPositive".into()
            ),
            (
                "cs.attr-suffix".into(),
                "Ledger.Xunit.AccountTests".into(),
                "NunitExplicit".into()
            ),
            (
                "cs.nested".into(),
                "Ledger.Xunit.AccountTests+Nested".into(),
                "DeepCase".into()
            ),
        ]
    );

    let block_ns = r"
namespace Outer
{
    namespace Inner
    {
        public record Suite
        {
            // r[verify cs.block]
            [Test]
            public void InBlockNs() {}
        }
    }
}
public class GlobalTests
{
    // r[verify cs.global]
    [TestMethod]
    public void NoNamespace() {}
}
";
    let (links, findings) = csharp::scan("dotnet/Block.cs", block_ns, &attrs);
    assert!(findings.is_empty(), "{findings:?}");
    let pairs: Vec<(String, String, String)> = links
        .into_iter()
        .map(|l| (l.id, l.binary, l.name))
        .collect();
    assert_eq!(
        pairs,
        [
            (
                "cs.block".into(),
                "Outer.Inner.Suite".into(),
                "InBlockNs".into()
            ),
            (
                "cs.global".into(),
                "GlobalTests".into(),
                "NoNamespace".into()
            ),
        ]
    );
}

#[test]
fn csharp_findings_for_invalid_markers() {
    let attrs = Adapter::CSharp.default_attributes();
    let bad = r#"
namespace Ledger.Bad;

public class BadTests
{
    // r[verify cs.blank]

    [Fact]
    public void AfterBlank() {}

    // r[verify cs.no-attr]
    [Obsolete]
    public void Helper() {}

    // r[verify cs.not-method]
    public int Field = 1;

    public string S = "// r[verify cs.in-string]";
    public void Inline() {} // r[verify cs.inline]
    // r[verify Bad_Id]
    [Fact]
    public void BadId() {}
}
// r[verify cs.eof]
"#;
    let (links, findings) = csharp::scan("dotnet/Bad.cs", bad, &attrs);
    assert!(links.is_empty(), "{links:?}");
    assert_eq!(findings.len(), 6, "{findings:?}");

    let top_level = "// r[verify cs.top]\n[Fact]\nvoid TopLevel() {}\n";
    let (links, findings) = csharp::scan("dotnet/Top.cs", top_level, &attrs);
    assert!(links.is_empty());
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].to_string().contains("not a test method"),
        "{findings:?}"
    );
}

// --- TypeScript ---

fn scan_ts(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let (links, findings) = typescript::scan("tests/sample.test.ts", text);
    (
        links
            .into_iter()
            .map(|l| (l.id, format!("{} {}", l.binary, l.name)))
            .collect(),
        findings.iter().map(ToString::to_string).collect(),
    )
}

fn tslink(id: &str, name: &str) -> (String, String) {
    (id.to_string(), format!("tests/sample.test.ts {name}"))
}

// r[verify adapter.typescript.links]
#[test]
fn ts_top_level_and_nested_describes_and_modifiers() {
    let text = r#"
// r[verify a.one]
test("top level", () => {});

// r[verify a.two]
it('single quoted', async () => {});

// r[verify a.three]
test(`template title`, async ({ page }) => {});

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
    assert_eq!(
        links,
        [
            tslink("a.one", "top level"),
            tslink("a.two", "single quoted"),
            tslink("a.three", "template title"),
            tslink("a.outer", "outer › in outer"),
            tslink("a.deep", "outer › inner › deep case"),
            tslink("a.after", "outer › after inner"),
            tslink("a.skip", "suite › skipped case"),
            tslink("a.cond", "suite › ci only"),
            tslink("a.cond-str", "suite › ci with string"),
            tslink("a.fixme", "suite › playwright fixme"),
            tslink("a.multi", "multiline suite › multiline test"),
        ]
    );
}

#[test]
fn ts_comments_escapes_strings_and_findings() {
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
            tslink("a.one", "shared"),
            tslink("a.two", "shared"),
            tslink("a.three", "shared"),
            tslink("a.four", "shared"),
        ]
    );

    let bad = r#"// r[verify a.blank]

test("x", () => {});
// r[verify a.code]
const x = 1;
// r[verify a.desc]
describe("d", () => {});
// r[verify a.dyn]
test(`hello ${name}`, () => {});
// r[verify a.eof]
"#;
    let (links, findings) = scan_ts(bad);
    assert!(links.is_empty());
    assert_eq!(findings.len(), 5, "{findings:?}");

    let inline = "test(\"x\", () => {}); // r[verify a.inline]\n// r[verify Bad_Id]\ntest(\"y\", () => {});\n";
    let (links, findings) = scan_ts(inline);
    assert!(links.is_empty());
    assert_eq!(findings.len(), 2, "{findings:?}");

    let in_str = "const a = \"// r[verify a.one]\";\nconst b = `\n// r[verify a.two]\n`;\ntest(\"ok\", () => {});\n";
    let (links, findings) = scan_ts(in_str);
    assert!(links.is_empty());
    assert!(findings.is_empty(), "{findings:?}");

    let escaped = r#"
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
    let (links, findings) = scan_ts(escaped);
    assert_eq!(findings.len(), 4, "{findings:?}");
    assert_eq!(
        links,
        [
            tslink("a.quoted", "outer (v1) › says \"hi\" \n\r\t\\ ' ` \\x (ok)"),
            tslink("a.after", "after"),
        ]
    );
}

// --- Recorded proof adapters ---

fn recorded_pairs(links: Vec<Link>) -> Vec<(String, String, String)> {
    links
        .into_iter()
        .map(|l| {
            assert!(l.recorded);
            (l.id, l.binary, l.name)
        })
        .collect()
}

// r[verify adapter.recorded.quint]
#[test]
fn quint_links_val_declarations_and_rejects_others() {
    let text = r#"
module bank {
  // r[verify q.one]
  // intervening comment
  val inv_positive = balance >= 0

  val x = "a \"b\" // r[verify q.in-str]"

  // r[verify q.two]
  pure val helper: int = 1

  // r[verify q.bad]
  action step = true

  // r[verify q.blank]

  val after_blank = true
  val inline = 1 // r[verify q.inline]
  // r[verify Bad_Id]
  val ok = true
}
// r[verify q.eof]

"#;
    let (links, findings) = quint::scan("specs/bank.qnt", text);
    assert_eq!(
        recorded_pairs(links),
        [
            ("q.one".into(), "quint".into(), "val inv_positive".into()),
            ("q.two".into(), "quint".into(), "val helper".into()),
        ]
    );
    assert_eq!(findings.len(), 5, "{findings:?}");
}

// r[verify adapter.recorded.typespec]
#[test]
fn typespec_links_op_and_model_through_decorators() {
    let text = r#"
// r[verify api.create]
// intervening comment
@post
@doc(
  "Creates an account"
)
op createAccount(@body req: CreateReq): Account;

// r[verify api.account]
@doc("Account")
model Account {
  id: string;
}

// r[verify api.inline]
@get op getAccount(): Account;

// r[verify api.blank]

model AfterBlank {}

// r[verify api.bad]
scalar Id extends string;

// r[verify api.eof]
"#;
    let (links, findings) = typespec::scan("api/main.tsp", text);
    assert_eq!(
        recorded_pairs(links),
        [
            (
                "api.create".into(),
                "typespec".into(),
                "op createAccount".into()
            ),
            (
                "api.account".into(),
                "typespec".into(),
                "model Account".into()
            ),
            (
                "api.inline".into(),
                "typespec".into(),
                "op getAccount".into()
            ),
        ]
    );
    assert_eq!(findings.len(), 3, "{findings:?}");
}

// r[verify adapter.typescript.blocks]
#[test]
fn js_and_ts_extensions_link_tests_jsx_and_standalone_brace_blocks() {
    let jsx_test = r#"
import { test } from "bun:test";

// r[verify js.jsx]
test("renders button", () => {
  const el = <button type="button">Save</button>;
  return el;
});
"#;
    for file in [
        "ui/app.test.js",
        "ui/app.test.jsx",
        "ui/app.test.mjs",
        "ui/app.test.cjs",
        "ui/app.test.tsx",
    ] {
        let (links, findings) = typescript::scan(file, jsx_test);
        assert!(findings.is_empty(), "{file}: {findings:?}");
        assert_eq!(links.len(), 1, "{file}");
        assert!(!links[0].recorded);
        assert_eq!(links[0].id, "js.jsx");
        assert_eq!(links[0].binary, file);
        assert_eq!(links[0].name, "renders button");
    }

    let block_text = r"
// r[verify js.block]
// intervening comment
{
  const x = 1;
}

// r[verify js.blank]

{
}

// r[verify js.bad]
if (true) {
}

// r[verify js.inline]
{ const y = 2; }

const z = 1; // r[verify js.same-line]
// r[verify Bad_Id]
{
}
// r[verify js.eof]
";
    for file in ["scripts/proof.js", "scripts/proof.mjs", "scripts/proof.ts"] {
        let (links, findings) = typescript::scan(file, block_text);
        assert_eq!(
            recorded_pairs(links),
            [("js.block".into(), "js".into(), "block:4".into())],
            "{file}"
        );
        assert_eq!(findings.len(), 6, "{file}: {findings:?}");
    }
}

// r[verify adapter.recorded.tla]
#[test]
fn tla_links_definitions_and_cfg_headers_and_directives() {
    let tla_src = r#"
---- MODULE Bank ----
(*
 * r[verify tla.inv]
 *)
\* intervening comment
TypeOK == balance \in Nat

(* single *)
S == "a \"b\" \* r[verify tla.in-str]"

(* r[verify tla.op] *)
Transfer(from, to, amt) == amt > 0

\* r[verify tla.local]
LOCAL Helper == TRUE

\* r[verify tla.unicode]
UnicodeInv ≜ balance ∈ ℕ

\* r[verify tla.unicode-op]
UnicodeOp(x, y) ≜ x + y > 0

\* r[verify tla.blank]

AfterBlank == TRUE

\* r[verify tla.bad]
VARIABLES balance
Inline == TRUE \* r[verify tla.inline]
\* r[verify Bad_Id]
Ok == TRUE
\* r[verify tla.eof]
====
"#;
    let (links, findings) = tla::scan("specs/Bank.tla", tla_src);
    assert_eq!(
        recorded_pairs(links),
        [
            ("tla.inv".into(), "tla".into(), "TypeOK".into()),
            ("tla.op".into(), "tla".into(), "Transfer".into()),
            ("tla.local".into(), "tla".into(), "Helper".into()),
            ("tla.unicode".into(), "tla".into(), "UnicodeInv".into()),
            ("tla.unicode-op".into(), "tla".into(), "UnicodeOp".into()),
        ]
    );
    assert_eq!(findings.len(), 5, "{findings:?}");

    let (eof_links, eof_findings) = tla::scan(
        "specs/Eof.tla",
        "---- MODULE Eof ----\n\\* r[verify tla.eof]\n",
    );
    assert!(eof_links.is_empty());
    assert_eq!(eof_findings.len(), 1, "{eof_findings:?}");

    let cfg = r"
\* Configuration for Bank
\* r[verify tla.header]

SPECIFICATION Spec
\* r[verify tla.cfg-inv]
INVARIANT TypeOK
\* r[verify tla.cfg-bad]
NOT_A_DIRECTIVE
\* r[verify tla.cfg-blank]

INVARIANT Other
\* r[verify tla.cfg-eof]
";
    let (cfg_links, cfg_findings) = tla::scan("specs/Bank.cfg", cfg);
    assert_eq!(cfg_findings.len(), 3, "{cfg_findings:?}");
    assert_eq!(
        recorded_pairs(cfg_links),
        [
            ("tla.header".into(), "tla".into(), "header".into()),
            (
                "tla.cfg-inv".into(),
                "tla".into(),
                "INVARIANT TypeOK".into()
            ),
        ]
    );

    let (empty_links, empty_findings) = tla::scan("specs/Empty.cfg", "\\* r[verify tla.empty]\n");
    assert!(empty_links.is_empty());
    assert_eq!(empty_findings.len(), 1);
}

// r[verify adapter.recorded.shell]
#[test]
fn shell_links_case_lines_with_configured_words() {
    let text = r#"
#!/usr/bin/env bash
# r[verify sh.one]
# intervening comment
check_case "prints version" --version

# r[verify sh.two]
run_test "exits cleanly" | cat

# r[verify sh.blank]

check_case "after blank"

# r[verify sh.bad]
echo "not a case word"

# r[verify sh.assign]
x=1

check_case "inline" # r[verify sh.inline]
# r[verify Bad_Id]
check_case "bad id"

# r[verify sh.eof]
"#;
    let words = vec!["check_case".to_string(), "run_test".to_string()];
    let (links, findings) = shell::scan("scripts/smoke.sh", text, &words);
    assert_eq!(
        recorded_pairs(links),
        [
            (
                "sh.one".into(),
                "shell".into(),
                "check_case \"prints version\" --version".into()
            ),
            (
                "sh.two".into(),
                "shell".into(),
                "run_test \"exits cleanly\" | cat".into()
            ),
        ]
    );
    assert_eq!(findings.len(), 6, "{findings:?}");

    let (links, findings) = shell::scan(
        "scripts/a.sh",
        "echo \"# r[verify sh.ignored]\"\ncheck_case \"ok\"\n",
        &["check_case".into()],
    );
    assert!(links.is_empty());
    assert!(findings.is_empty());
}

// r[verify adapter.likec4]
#[test]
fn likec4_links_elements_extend_and_metadata_requirements() {
    let text = r"
specification {
  element service
}
model {
  ruex = service 'ruex' {
    // r[verify api.gateway]
    // intervening comment
    gateway = service 'Gateway' {
      metadata {
        requirements ['api.health', 'api.account']
        owner 'platform'
      }
    }

    // r[verify bad.blank]

    accounts = service 'Accounts' {
      metadata {
        requirements 'acc.balance'
      }
    }

    // r[verify bad.rel]
    gateway -> accounts 'calls'

    // r[verify bad.meta]
    worker = service 'Worker' {
      metadata {
        requirements ['Bad_Id']
      }
    }
  }

  // r[verify ext.req]
  extend ruex.gateway {
    description 'extended'
  }
}
// r[verify bad.eof]
";
    let (carries, findings) = likec4::scan("architecture/ruex.c4", text);
    let pairs: Vec<(String, String)> = carries.into_iter().map(|c| (c.element, c.id)).collect();
    assert_eq!(
        pairs,
        [
            ("ruex.gateway".into(), "api.gateway".into()),
            ("ruex.gateway".into(), "api.health".into()),
            ("ruex.gateway".into(), "api.account".into()),
            ("ruex.accounts".into(), "acc.balance".into()),
            ("ruex.worker".into(), "bad.meta".into()),
            ("ruex.gateway".into(), "ext.req".into()),
        ]
    );
    assert_eq!(findings.len(), 4, "{findings:?}");
}
