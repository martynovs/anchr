//! Tests for core modules: `baseline`, `check`, `config`, `evaluate`, `finding`, `id`, `junit`,
//! `pages`, `project`, and `report`.

use std::fs;

use anchr::baseline::{self, Baseline};
use anchr::check::{check, collect_pages};
use anchr::config::{Adapter, Config, Forge, ForgeKind, expand};
use anchr::evaluate::{Counts, Entry, State, evaluate};
use anchr::finding::Finding;
use anchr::id;
use anchr::junit::{Junit, Lookup, Outcome};
use anchr::link::Link;
use anchr::pages::{self, Requirement};
use anchr::project::Project;
use anchr::report;
use tempfile::TempDir;

// --- id ---

// r[verify markers.id-grammar]
#[test]
fn id_dotted_lowercase_and_malformed_and_parent() {
    for valid in [
        "a",
        "gate.junit",
        "account.open-cap.funded-refused",
        "a1.b-2",
    ] {
        assert!(id::is_valid(valid), "{valid}");
    }
    for invalid in [
        "", ".", "a.", ".a", "a..b", "A", "a.B", "1a", "a.1b", "-a", "a_b", "a b", "a.b ", "é",
    ] {
        assert!(!id::is_valid(invalid), "{invalid:?}");
    }
    assert_eq!(id::parent("a.b.c"), Some("a.b"));
    assert_eq!(id::parent("a.b"), Some("a"));
    assert_eq!(id::parent("a"), None);
}

// --- finding ---

#[test]
fn finding_prints_its_place_then_its_message() {
    assert_eq!(
        Finding::new("a/b.md", 7, "bad").to_string(),
        "a/b.md:7: bad"
    );
    assert_eq!(
        Finding::new("junit.xml", 0, "bad").to_string(),
        "junit.xml: bad"
    );
}

// --- baseline ---

#[test]
fn baseline_parse_and_render() {
    let (base, findings) = Baseline::parse("b.txt", "a.b\n\n  c.d  \n");
    assert_eq!(base.ids, [("a.b".to_string(), 1), ("c.d".to_string(), 3)]);
    assert!(findings.is_empty());
    assert!(base.contains("c.d") && !base.contains("a"));

    let (base, findings) = Baseline::parse("b.txt", "a.b\nNot An Id\n");
    assert_eq!(base.ids.len(), 1);
    assert_eq!(
        findings[0].to_string(),
        "b.txt:2: baseline line `Not An Id` is no requirement id"
    );

    assert_eq!(
        baseline::render(&["b".into(), "a".into(), "b".into()]),
        "a\nb\n"
    );
}

// --- pages ---

fn page_ids(text: &str) -> Vec<String> {
    pages::scan("p.md", text)
        .0
        .into_iter()
        .map(|r| r.id)
        .collect()
}

fn page_findings(text: &str) -> Vec<String> {
    pages::scan("p.md", text)
        .1
        .iter()
        .map(ToString::to_string)
        .collect()
}

// r[verify markers.pages]
#[test]
fn pages_scan_markers_fences_and_findings() {
    let (reqs, found) = pages::scan(
        "p.md",
        "# Title\n\nr[gate.junit]\nThe gate writes a JUnit.\n",
    );
    assert_eq!(
        reqs,
        [Requirement {
            id: "gate.junit".into(),
            file: "p.md".into(),
            line: 3
        }]
    );
    assert!(found.is_empty());

    assert_eq!(
        page_ids("r[a.b]\nWhole.\n\nr[a.b.c]\nCase.\n"),
        ["a.b", "a.b.c"]
    );
    assert_eq!(page_ids("  r[a.b]  \nText.\n"), ["a.b"]);
    assert_eq!(
        page_findings("r[Bad_Id]\nText.\n"),
        ["p.md:1: malformed requirement id `Bad_Id`"]
    );
    assert!(page_ids("r[Bad_Id]\nText.\n").is_empty());
    assert_eq!(
        page_findings("r[a.b]\n\nText.\n"),
        ["p.md:1: requirement `a.b` is above no paragraph"]
    );
    assert_eq!(
        page_findings("r[a.b]"),
        ["p.md:1: requirement `a.b` is above no paragraph"]
    );
    assert_eq!(
        page_findings("r[a.b]\n# Head\n"),
        ["p.md:1: requirement `a.b` is above no paragraph"]
    );
    assert_eq!(
        page_findings("r[a.b]\nr[a.c]\nText.\n"),
        ["p.md:1: requirement `a.b` is above no paragraph"]
    );
    assert_eq!(
        page_ids("```\nr[a.b]\nText.\n```\n~~~md\nr[a.c]\nText.\n~~~\nr[a.d]\nText.\n"),
        ["a.d"]
    );
    assert!(
        page_ids("Write `r[a.b]` above a paragraph.\nThe line r[a.b] is a marker.\n").is_empty()
    );
    assert_eq!(
        page_ids("````\n```\nr[a.b]\nText.\n````\nr[a.c]\nText.\n"),
        ["a.c"]
    );

    // Heading markers (Option C): levels 4-6 with valid dotted lowercase id.
    let heading_doc = "## `not.a.marker`\n\n#### `gate.junit`\n\nWrites JUnit.\n\n##### `gate.other`\nDirect line.\n\n#### Normal Heading\nText.\n\n#### `gate.empty`\n\n#### `gate.next`\nNext.\n";
    let (hreqs, hfindings) = pages::scan("h.md", heading_doc);
    assert_eq!(
        hreqs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["gate.junit", "gate.other", "gate.next"]
    );
    assert_eq!(
        hfindings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["h.md:13: requirement `gate.empty` is above no paragraph"]
    );
}

// --- config ---

// r[verify config.schema]
#[test]
fn config_parse_load_expand_and_adapters() {
    let full = r#"
pages = ["handbook/**/*.md"]
baseline = "just/anchr/baseline.txt"
junit = ["target/**/junit.xml"]

[[source]]
adapter = "rust"
globs = ["crates/*/src/**/*.rs"]

[[source]]
adapter = "rust"
globs = ["dtest/**/*.rs"]
test-attributes = ["test", "quint_run"]
"#;
    let config = Config::parse(full).unwrap();
    assert_eq!(config.pages, ["handbook/**/*.md"]);
    assert_eq!(config.baseline.as_deref(), Some("just/anchr/baseline.txt"));
    assert_eq!(config.junit, ["target/**/junit.xml"]);
    assert_eq!(config.sources.len(), 2);
    assert_eq!(config.sources[0].test_attributes, Vec::<String>::new());
    assert_eq!(config.sources[1].test_attributes, ["test", "quint_run"]);
    assert_eq!(config.sources[0].adapter, Some(Adapter::Rust));
    assert_eq!(Adapter::Rust.default_attributes(), ["test", "tokio::test"]);
    assert!(
        Adapter::CSharp
            .default_attributes()
            .contains(&"Fact".to_string())
    );
    assert!(
        Adapter::CSharp
            .default_attributes()
            .contains(&"Test".to_string())
    );
    assert!(Adapter::TypeScript.default_attributes().is_empty());

    let minimal = Config::parse("pages = [\"a.md\"]\n").unwrap();
    assert!(minimal.baseline.is_none() && minimal.junit.is_empty() && minimal.sources.is_empty());

    let _ = Config::parse("baseline = \"b\"\n").unwrap_err();
    let _ = Config::parse("pages = []\nbaseline = \"b\"\nbaselne = \"c\"\n").unwrap_err();
    let _ = Config::parse(
        "pages = []\nbaseline = \"b\"\n[[source]]\nadapter = \"cobol\"\nglobs = []\n",
    )
    .unwrap_err();
    let _ = Config::parse(
        "pages = []\nbaseline = \"b\"\n[[source]]\nadapter = \"rust\"\nglobs = []\nglob = []\n",
    )
    .unwrap_err();

    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("anchr.toml"),
        "pages = [\"a.md\"]\nbaseline = \"b\"\n",
    )
    .unwrap();
    let (_, root) = Config::load(&dir.path().join("anchr.toml")).unwrap();
    assert_eq!(root, dir.path());
    assert!(
        Config::load(&dir.path().join("none.toml"))
            .unwrap_err()
            .contains("cannot read")
    );

    let dir = TempDir::new().unwrap();
    for file in ["b/two.md", "a/one.md", "a/deep/three.md", "a/skip.txt"] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let found = expand(dir.path(), &["**/*.md".to_string()]).unwrap();
    assert_eq!(found, ["a/deep/three.md", "a/one.md", "b/two.md"]);
    let err = expand(
        dir.path(),
        &["a/*.md".to_string(), "nothing/*.md".to_string()],
    )
    .unwrap_err();
    assert_eq!(err, "glob `nothing/*.md` matches no file");

    let dir = TempDir::new().unwrap();
    let root = dir.path().join("[x]");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.md"), "").unwrap();
    assert_eq!(expand(&root, &["*.md".to_string()]).unwrap(), ["a.md"]);

    let all_adapters = r#"
pages = ["docs/*.md"]
baseline = "b.txt"

[[source]]
adapter = "csharp"
globs = ["dotnet/**/*.cs"]

[[source]]
adapter = "typescript"
globs = ["web/**/*.test.ts"]

[[source]]
adapter = "quint"
globs = ["specs/*.qnt"]

[[source]]
adapter = "tla+"
globs = ["specs/*.tla"]

[[source]]
adapter = "typespec"
globs = ["api/*.tsp"]

[[source]]
adapter = "js"
globs = ["scripts/*.js"]

[[source]]
adapter = "mjs"
globs = ["scripts/*.mjs"]

[[source]]
adapter = "shell"
globs = ["scripts/*.sh"]
case-words = ["check_case", "run_case"]
"#;
    let config = Config::parse(all_adapters).unwrap();
    let adapters: Vec<Option<Adapter>> = config.sources.iter().map(|s| s.adapter).collect();
    assert_eq!(
        adapters,
        [
            Some(Adapter::CSharp),
            Some(Adapter::TypeScript),
            Some(Adapter::Quint),
            Some(Adapter::Tla),
            Some(Adapter::TypeSpec),
            Some(Adapter::TypeScript),
            Some(Adapter::TypeScript),
            Some(Adapter::Shell),
        ]
    );
    assert_eq!(config.sources[7].case_words, ["check_case", "run_case"]);

    assert_eq!(Adapter::from_path("a.rs"), Some(Adapter::Rust));
    assert_eq!(Adapter::from_path("A.cs"), Some(Adapter::CSharp));
    for ext in ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"] {
        assert_eq!(
            Adapter::from_path(&format!("a.test.{ext}")),
            Some(Adapter::TypeScript),
            "{ext}"
        );
    }
    assert_eq!(Adapter::from_path("a.qnt"), Some(Adapter::Quint));
    assert_eq!(Adapter::from_path("a.tla"), Some(Adapter::Tla));
    assert_eq!(Adapter::from_path("a.cfg"), Some(Adapter::Tla));
    assert_eq!(Adapter::from_path("a.tsp"), Some(Adapter::TypeSpec));
    assert_eq!(Adapter::from_path("a.sh"), Some(Adapter::Shell));
    assert_eq!(Adapter::from_path("a.bash"), Some(Adapter::Shell));
    assert_eq!(Adapter::from_path("a.unknown"), None);

    let missing_words = "pages = [\"a.md\"]\nbaseline = \"b.txt\"\n[[source]]\nadapter = \"shell\"\nglobs = [\"a.sh\"]\n";
    assert!(
        Config::parse(missing_words)
            .unwrap_err()
            .contains("case-words")
    );

    let empty_forge = "pages = [\"a.md\"]\n[forge]\nurl = \"  \"\n";
    assert!(
        Config::parse(empty_forge)
            .unwrap_err()
            .contains("forge.url")
    );

    let gh = Config::parse("pages = [\"a.md\"]\n[forge]\nurl = \"https://github.com/o/r.git/\"\n")
        .unwrap()
        .forge
        .unwrap();
    assert_eq!(gh.branch, "main");
    assert_eq!(gh.resolved_kind(), ForgeKind::GitHub);
    assert_eq!(
        gh.file_url("tests/a.rs", 42, None),
        "https://github.com/o/r/blob/main/tests/a.rs#L42"
    );
    assert_eq!(
        gh.file_url("tests/a.rs", 42, Some("pr/12")),
        "https://github.com/o/r/blob/pr/12/tests/a.rs#L42"
    );

    let gl = Forge {
        url: "https://gitlab.example.com/o/r".into(),
        branch: "trunk".into(),
        kind: None,
    };
    assert_eq!(
        gl.file_url("src/lib.rs", 7, None),
        "https://gitlab.example.com/o/r/-/blob/trunk/src/lib.rs#L7"
    );
    let cb = Forge {
        url: "https://codeberg.org/o/r".into(),
        branch: "main".into(),
        kind: None,
    };
    assert_eq!(
        cb.file_url("src/lib.rs", 7, None),
        "https://codeberg.org/o/r/src/branch/main/src/lib.rs#L7"
    );
    let bb = Forge {
        url: "https://bitbucket.org/o/r".into(),
        branch: "main".into(),
        kind: None,
    };
    assert_eq!(
        bb.file_url("src/lib.rs", 7, None),
        "https://bitbucket.org/o/r/src/main/src/lib.rs#lines-7"
    );
    let explicit = Forge {
        url: "https://git.internal.corp/o/r".into(),
        branch: "main".into(),
        kind: Some(ForgeKind::GitLab),
    };
    assert_eq!(explicit.resolved_kind(), ForgeKind::GitLab);
}

// --- check ---

fn req(id: &str) -> Requirement {
    Requirement {
        id: id.to_string(),
        file: "p.md".into(),
        line: 4,
    }
}

fn rlink(id: &str) -> Link {
    Link::test(id, "t.rs", 9, "b", "n")
}

fn mk_baseline(ids: &[&str]) -> Baseline {
    Baseline {
        file: "base.txt".into(),
        ids: ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.to_string(), i + 1))
            .collect(),
    }
}

fn check_found(requirements: &[Requirement], links: &[Link], baseline: &Baseline) -> Vec<String> {
    check(requirements, links, baseline)
        .iter()
        .map(ToString::to_string)
        .collect()
}

// r[verify check.baseline]
#[test]
fn check_collect_pages_and_rules() {
    let to_pages = |items: &[(&str, &str)]| -> Vec<(String, String)> {
        items
            .iter()
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect()
    };

    let (requirements, findings) = collect_pages(&to_pages(&[
        ("a.md", "r[x.y]\nOne.\n"),
        ("b.md", "intro\n\nr[x.y]\nTwo.\n"),
    ]));
    assert_eq!(requirements.len(), 1);
    assert_eq!(requirements[0].file, "a.md");
    assert_eq!(
        findings[0].to_string(),
        "b.md:3: requirement `x.y` is already defined at a.md:1"
    );

    let (_, findings) = collect_pages(&to_pages(&[("a.md", "r[x]\nOne.\n\nr[x]\nTwo.\n")]));
    assert_eq!(
        findings[0].to_string(),
        "a.md:4: requirement `x` is already defined at a.md:1"
    );

    let (requirements, findings) = collect_pages(&to_pages(&[("a.md", "r[Bad]\nText.\n")]));
    assert!(requirements.is_empty());
    assert_eq!(findings.len(), 1);

    assert_eq!(
        check_found(&[req("a")], &[], &mk_baseline(&[])),
        ["p.md:4: requirement `a` has no link and is not in the baseline"]
    );
    assert!(check_found(&[req("a")], &[], &mk_baseline(&["a"])).is_empty());
    assert!(check_found(&[req("a")], &[rlink("a")], &mk_baseline(&[])).is_empty());
    assert_eq!(
        check_found(&[req("a")], &[rlink("a")], &mk_baseline(&["a"])),
        ["base.txt:1: baseline line `a` is linked now: remove it"]
    );
    assert_eq!(
        check_found(&[req("a")], &[], &mk_baseline(&["a", "gone"])),
        ["base.txt:2: baseline line `gone` names no requirement"]
    );
    assert_eq!(
        check_found(&[req("a")], &[rlink("a"), rlink("nope")], &mk_baseline(&[])),
        ["t.rs:9: `r[verify nope]` names no requirement"]
    );

    let reqs = [req("a"), req("a.x"), req("a.y")];
    assert_eq!(
        check_found(
            &reqs,
            &[rlink("a"), rlink("a.x"), rlink("a.y")],
            &mk_baseline(&[])
        ),
        ["t.rs:9: `r[verify a]` names a requirement with cases: link a.x, a.y"]
    );
    assert_eq!(
        check_found(&reqs, &[rlink("a.x"), rlink("a.y")], &mk_baseline(&["a"])),
        ["base.txt:1: baseline line `a` names a requirement with cases: baseline a.x, a.y"]
    );
    assert!(check_found(&reqs, &[rlink("a.x")], &mk_baseline(&["a.y"])).is_empty());
    assert_eq!(
        check_found(&reqs, &[rlink("a.x")], &mk_baseline(&[])),
        ["p.md:4: requirement `a.y` has no link and is not in the baseline"]
    );

    let got = check_found(&[req("b"), req("a")], &[], &mk_baseline(&[]));
    assert_eq!(got.len(), 2);
    assert!(got[0] <= got[1]);
}

// --- junit ---

const NEXTEST: &str = include_str!("fixtures/project/junit.xml");
const INT: &str = "ruex-a::integration";

fn parse_junit(xml: &str) -> Junit {
    let mut junit = Junit::default();
    junit.add("a.xml", xml);
    junit
}

// r[verify junit.parsing]
#[test]
fn junit_nextest_bun_playwright_and_edge_cases() {
    let junit = parse_junit(NEXTEST);
    assert!(junit.malformed.is_empty());
    assert_eq!(
        junit.lookup(INT, "probe::kept"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        junit.lookup(INT, "probe::failing"),
        Lookup::Ran(Outcome::Failed)
    );
    assert_eq!(junit.lookup(INT, "probe::ignored"), Lookup::Skipped);
    assert_eq!(junit.lookup(INT, "root_case"), Lookup::Ran(Outcome::Passed));
    assert_eq!(
        junit.lookup("ruex-a", "inner::tests::unit_in_lib"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        junit.lookup("ruex-a::bin/ruex-a", "tests::unit_in_bin"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(junit.lookup(INT, "probe::deleted"), Lookup::SuiteOnly);
    assert_eq!(junit.lookup("other::binary", "probe::kept"), Lookup::Absent);

    let xml = r#"<testsuites><testsuite name="s">
        <testcase name="e" classname="s"><error message="boom"/></testcase>
        <testcase name="f" classname="s"><flakyFailure message="once"/></testcase>
    </testsuite></testsuites>"#;
    let j = parse_junit(xml);
    assert_eq!(j.lookup("s", "e"), Lookup::Ran(Outcome::Failed));
    assert_eq!(j.lookup("s", "f"), Lookup::Ran(Outcome::Passed));

    let nested = r#"<testsuites><testsuite name="file"><testsuite name="outer"><testcase name="t"/></testsuite></testsuite></testsuites>"#;
    assert_eq!(
        parse_junit(nested).lookup("outer", "t"),
        Lookup::Ran(Outcome::Passed)
    );

    let skipped = r#"<testsuites><testsuite name="s"><testcase name="t"><skipped/></testcase></testsuite></testsuites>"#;
    let passed = r#"<testsuites><testsuite name="s"><testcase name="t"/></testsuite></testsuites>"#;
    let mut merged = Junit::default();
    merged.add("one.xml", skipped);
    assert_eq!(merged.lookup("s", "t"), Lookup::Skipped);
    merged.add("two.xml", passed);
    assert_eq!(merged.lookup("s", "t"), Lookup::Ran(Outcome::Passed));

    for bad in [
        "",
        "not xml at all",
        "<testsuites><testsuite name=\"s\"></testsuites>",
        "<html/>",
        r#"<testsuites><testsuite name="s"><testcase name="t"/></testsuite>"#,
    ] {
        let j = parse_junit(bad);
        assert_eq!(j.malformed, ["a.xml"], "{bad:?}");
        assert_eq!(j.lookup("s", "t"), Lookup::SuiteOnly, "{bad:?}");
    }

    assert_eq!(
        parse_junit(r#"<testsuites><testcase name="t" classname="loose"/></testsuites>"#)
            .lookup("loose", "t"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        parse_junit(r#"<testsuites><testsuite name="s"><failure/><skipped/><testcase name="t"><failure/><skipped/></testcase></testsuite></testsuites>"#)
            .lookup("s", "t"),
        Lookup::Ran(Outcome::Failed)
    );

    let empty = parse_junit(r#"<testsuites name="nextest-run" tests="0"></testsuites>"#);
    assert!(empty.malformed.is_empty());
    assert_eq!(empty.lookup("s", "t"), Lookup::Absent);
}

// r[verify junit.parsing]
#[test]
fn junit_bun_and_playwright_path_matching() {
    let bun = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="bun test" tests="4" failures="1" skipped="1">
  <testsuite name="tests/sample.test.ts" file="tests/sample.test.ts" tests="4">
    <testcase name="top level" classname="" />
    <testsuite name="outer" file="tests/sample.test.ts" tests="3">
      <testcase name="in outer" classname="outer" />
      <testsuite name="inner" file="tests/sample.test.ts" tests="2">
        <testcase name="deep failing" classname="inner &gt; outer">
          <failure message="boom" />
        </testcase>
        <testcase name="deep skipped" classname="inner &gt; outer">
          <skipped />
        </testcase>
      </testsuite>
    </testsuite>
  </testsuite>
</testsuites>"#;
    let bj = parse_junit(bun);
    assert_eq!(
        bj.lookup_path("web/tests/sample.test.ts", "top level"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        bj.lookup_path("web/tests/sample.test.ts", "outer › in outer"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        bj.lookup_path("web/tests/sample.test.ts", "outer › inner › deep failing"),
        Lookup::Ran(Outcome::Failed)
    );
    assert_eq!(
        bj.lookup_path("web/tests/sample.test.ts", "outer › inner › deep skipped"),
        Lookup::Skipped
    );
    assert_eq!(
        bj.lookup_path("web/tests/sample.test.ts", "deleted"),
        Lookup::SuiteOnly
    );
    assert_eq!(
        bj.lookup_path("web/tests/other.test.ts", "top level"),
        Lookup::Absent
    );

    let pw = r#"<testsuites>
  <testsuite name="login.spec.ts" hostname="chromium" tests="2" failures="1">
    <testcase name="Auth › signs in" classname="login.spec.ts" />
    <testcase name="[chromium] › Auth › rejects bad password" classname="login.spec.ts">
      <failure message="expected 401" />
    </testcase>
  </testsuite>
</testsuites>"#;
    let pj = parse_junit(pw);
    assert_eq!(
        pj.lookup_path("e2e/login.spec.ts", "Auth › signs in"),
        Lookup::Ran(Outcome::Passed)
    );
    assert_eq!(
        pj.lookup_path("e2e/login.spec.ts", "Auth › rejects bad password"),
        Lookup::Ran(Outcome::Failed)
    );
    assert_eq!(
        pj.lookup_path("e2e/login.spec.ts", "Auth › missing"),
        Lookup::SuiteOnly
    );
}

// --- evaluate ---

// r[verify eval.states]
#[test]
fn evaluate_states_parents_recorded_and_counts() {
    let xml = r#"<testsuites><testsuite name="b">
        <testcase name="passes" classname="b"/>
        <testcase name="fails" classname="b"><failure message="x"/></testcase>
        <testcase name="skips" classname="b"><skipped/></testcase>
    </testsuite></testsuites>"#;
    let j = parse_junit(xml);
    let link = |id: &str, binary: &str, name: &str| Link::test(id, "t.rs", 1, binary, name);
    let states =
        |reqs: &[Requirement], links: &[Link], junit: Option<&Junit>| -> Vec<(String, State)> {
            evaluate(reqs, links, junit)
                .into_iter()
                .map(|e| (e.requirement.id, e.state))
                .collect()
        };
    let one = |links: &[Link], junit: Option<&Junit>| states(&[req("a")], links, junit)[0].1;

    assert_eq!(one(&[], None), State::Unlinked);
    assert_eq!(one(&[], Some(&j)), State::Unlinked);
    assert_eq!(one(&[link("a", "b", "passes")], Some(&j)), State::Satisfied);
    assert_eq!(one(&[link("a", "b", "fails")], Some(&j)), State::Failed);
    assert_eq!(
        one(&[link("a", "b", "deleted")], Some(&j)),
        State::NoEvidence
    );
    assert_eq!(
        one(&[link("a", "other", "passes")], Some(&j)),
        State::NotEvaluated
    );
    assert_eq!(
        one(&[link("a", "b", "skips")], Some(&j)),
        State::NotEvaluated
    );
    assert_eq!(one(&[link("a", "b", "passes")], None), State::NotEvaluated);

    let multi = [
        link("a", "b", "passes"),
        link("a", "b", "deleted"),
        link("a", "b", "fails"),
    ];
    assert_eq!(one(&multi, Some(&j)), State::Failed);
    assert_eq!(one(&multi[..2], Some(&j)), State::NoEvidence);
    assert_eq!(
        one(
            &[link("a", "b", "passes"), link("a", "b", "skips")],
            Some(&j)
        ),
        State::NotEvaluated
    );

    assert_eq!(
        states(&[req("a"), req("b")], &[link("b", "b", "passes")], Some(&j)),
        [
            ("a".to_string(), State::Unlinked),
            ("b".to_string(), State::Satisfied)
        ]
    );
}

// r[verify eval.states]
#[test]
fn evaluate_parents_recorded_and_counts() {
    let xml = r#"<testsuites><testsuite name="b">
        <testcase name="passes" classname="b"/>
        <testcase name="fails" classname="b"><failure message="x"/></testcase>
    </testsuite></testsuites>"#;
    let j = parse_junit(xml);
    let link = |id: &str, binary: &str, name: &str| Link::test(id, "t.rs", 1, binary, name);
    let states =
        |reqs: &[Requirement], links: &[Link], junit: Option<&Junit>| -> Vec<(String, State)> {
            evaluate(reqs, links, junit)
                .into_iter()
                .map(|e| (e.requirement.id, e.state))
                .collect()
        };
    let one = |links: &[Link], junit: Option<&Junit>| states(&[req("a")], links, junit)[0].1;

    let family = [req("a"), req("a.x"), req("a.y")];
    assert_eq!(
        states(
            &family,
            &[link("a.x", "b", "passes"), link("a.y", "b", "passes")],
            Some(&j)
        )[0]
        .1,
        State::Satisfied
    );
    assert_eq!(
        states(
            &family,
            &[link("a.x", "b", "passes"), link("a.y", "b", "fails")],
            Some(&j)
        )[0]
        .1,
        State::Failed
    );
    assert_eq!(
        states(&family, &[link("a.x", "b", "passes")], Some(&j))[0].1,
        State::Unlinked
    );

    let grand = [req("a"), req("a.b"), req("a.b.c")];
    assert_eq!(
        states(&grand, &[link("a.b.c", "b", "fails")], Some(&j))
            .iter()
            .map(|(_, s)| *s)
            .collect::<Vec<_>>(),
        [State::Failed; 3]
    );

    assert!(
        evaluate(&[req("a.b"), req("a.bc")], &[], None)
            .iter()
            .all(|e| e.cases.is_empty())
    );

    let counts = Counts::of(&evaluate(
        &[req("a"), req("a.x"), req("a.y"), req("c")],
        &[link("a.x", "b", "passes"), link("a.y", "b", "fails")],
        Some(&j),
    ));
    assert_eq!(
        counts,
        Counts {
            satisfied: 1,
            failed: 1,
            unlinked: 1,
            ..Counts::default()
        }
    );
    assert_eq!(
        counts.to_string(),
        "satisfied 1, failed 1, no-evidence 0, not-evaluated 0, recorded 0, unlinked 1"
    );

    let rec = Link::recorded("a", "specs/a.qnt", 3, "quint", "val ok");
    assert_eq!(one(std::slice::from_ref(&rec), None), State::Recorded);
    assert_eq!(one(std::slice::from_ref(&rec), Some(&j)), State::Recorded);
    assert_eq!(
        one(&[rec, link("a", "b", "passes")], Some(&j)),
        State::Satisfied
    );

    let names: Vec<String> = [
        State::Satisfied,
        State::Failed,
        State::NoEvidence,
        State::NotEvaluated,
        State::Recorded,
        State::Unlinked,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(
        names,
        [
            "satisfied",
            "failed",
            "no-evidence",
            "not-evaluated",
            "recorded",
            "unlinked"
        ]
    );
}

// --- project ---

#[test]
fn project_load_check_and_evaluate() {
    const CONFIG: &str = "pages = [\"docs/*.md\"]\nbaseline = \"base.txt\"\n\n[[source]]\nadapter = \"rust\"\nglobs = [\"tests/*.rs\"]\n";
    let make = |files: &[(&str, &str)]| -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, content) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, content).unwrap();
        }
        dir
    };
    let load = |dir: &TempDir| -> Result<Project, String> {
        let config = Config::parse(CONFIG)?;
        Project::load(&config, dir.path())
    };
    let base_files = || {
        vec![
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("docs/a.md", "r[a.one]\nText.\n\nr[a.two]\nText.\n"),
            ("tests/t.rs", "// r[verify a.one]\n#[test]\nfn one() {}\n"),
        ]
    };

    let dir = make(&base_files());
    let project = load(&dir).unwrap();
    assert_eq!(project.requirements.len(), 2);
    assert_eq!(project.links.len(), 1);
    assert!(project.baseline.ids.is_empty());
    assert_eq!(
        project
            .check()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["docs/a.md:4: requirement `a.two` has no link and is not in the baseline"]
    );

    let mut files = base_files();
    files.push(("base.txt", "a.two\n"));
    assert!(load(&make(&files)).unwrap().check().is_empty());

    let dir = make(&base_files());
    let dup_config = Config::parse(&format!(
        "{CONFIG}\n[[source]]\nadapter = \"rust\"\nglobs = [\"tests/t.rs\"]\n"
    ))
    .unwrap();
    assert_eq!(
        Project::load(&dup_config, dir.path()).unwrap().links.len(),
        1
    );

    let empty_dir = make(&[("Cargo.toml", "[package]\nname = \"p\"\n")]);
    assert_eq!(
        load(&empty_dir).unwrap_err(),
        "glob `docs/*.md` matches no file"
    );

    let entries = load(&dir).unwrap().evaluate(None);
    assert_eq!(entries[0].links.len(), 1);
    assert_eq!(entries[1].links.len(), 0);

    // Unknown extension or shell without case-words in flat `sources` returns an error.
    let bad_ext_dir = make(&[("docs/a.md", "r[a]\nText.\n"), ("src/a.txt", "")]);
    let bad_ext_cfg =
        Config::parse("pages = [\"docs/*.md\"]\nsources = [\"src/*.txt\"]\n").unwrap();
    assert!(
        Project::load(&bad_ext_cfg, bad_ext_dir.path())
            .unwrap_err()
            .contains("unknown extension")
    );

    let bad_sh_dir = make(&[("docs/a.md", "r[a]\nText.\n"), ("scripts/a.sh", "")]);
    let bad_sh_cfg =
        Config::parse("pages = [\"docs/*.md\"]\nsources = [\"scripts/*.sh\"]\n").unwrap();
    assert!(
        Project::load(&bad_sh_cfg, bad_sh_dir.path())
            .unwrap_err()
            .contains("case-words")
    );
}

// --- report ---

fn sample_entries() -> Vec<Entry> {
    let requirements: Vec<Requirement> = ["a", "a.x", "a.y", "b", "c"]
        .iter()
        .enumerate()
        .map(|(i, id)| Requirement {
            id: (*id).to_string(),
            file: "p.md".into(),
            line: i + 1,
        })
        .collect();
    let link = |id: &str, name: &str| Link::test(id, "t.rs", 7, "bin", name);
    let links = [link("a.x", "ok"), link("a.y", "bad"), link("b", "gone")];
    let j = parse_junit(
        r#"<testsuites><testsuite name="bin"><testcase name="ok"/><testcase name="bad"><failure/></testcase></testsuite></testsuites>"#,
    );
    evaluate(&requirements, &links, Some(&j))
}

#[test]
fn report_text_and_json() {
    let expected = "satisfied 1\nfailed 1\nno-evidence 1\nnot-evaluated 0\nrecorded 0\nunlinked 1\n\
        failed a (p.md:1)\n\
        failed a.y (p.md:3)\n  failed bin bad (t.rs:7)\n\
        no-evidence b (p.md:4)\n  no-evidence bin gone (t.rs:7)\n\
        unlinked c (p.md:5)\n";
    assert_eq!(report::text(&sample_entries()), expected);

    let value: serde_json::Value = serde_json::from_str(&report::json(&sample_entries())).unwrap();
    assert_eq!(value["counts"]["satisfied"], 1);
    assert_eq!(value["counts"]["no-evidence"], 1);
    let requirements = value["requirements"].as_array().unwrap();
    assert_eq!(requirements.len(), 5);
    assert_eq!(requirements[0]["id"], "a");
    assert_eq!(requirements[0]["cases"], serde_json::json!(["a.x", "a.y"]));
    assert_eq!(requirements[2]["state"], "failed");
    assert_eq!(requirements[2]["links"][0]["test"]["name"], "bad");
    assert_eq!(requirements[3]["links"][0]["state"], "no-evidence");
    assert_eq!(requirements[4]["state"], "unlinked");
    assert_eq!(requirements[4]["file"], "p.md");
}

#[test]
fn mdbook_process_handles_items_and_errors() {
    use anchr::mdbook;
    use std::path::Path;

    let _ = mdbook::process("not json", Path::new("anchr.toml"), &[], None).unwrap_err();
    let _ = mdbook::process("{}", Path::new("anchr.toml"), &[], None).unwrap_err();

    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("anchr.toml"),
        "pages = [\"p.md\"]\nbaseline = \"b.txt\"\n",
    )
    .unwrap();
    fs::write(dir.path().join("p.md"), "#### `req.one`\n\nProse.\n").unwrap();
    let payload = serde_json::json!([
        { "root": dir.path().to_str().unwrap() },
        {
            "items": [
                "Separator",
                { "Chapter": {} },
                { "Chapter": { "content": "#### `req.one`\n\nProse.\n", "sub_items": [] } }
            ]
        }
    ]);
    let out = mdbook::process(&payload.to_string(), Path::new("anchr.toml"), &[], None).unwrap();
    assert!(out.contains("req.one") && out.contains("unlinked"), "{out}");

    let abs_payload = serde_json::json!([{}, { "items": [] }]);
    let abs_out = mdbook::process(
        &abs_payload.to_string(),
        &dir.path().join("anchr.toml"),
        &[],
        None,
    )
    .unwrap();
    assert_eq!(abs_out, "{\"items\":[]}");
    assert_eq!(
        anchr::preview::escape_html("a & <b> \"c\""),
        "a &amp; &lt;b&gt; &quot;c&quot;"
    );
}

#[test]
fn issue_8_passing_test_plus_recorded_proof_is_satisfied() {
    let reqs = vec![
        Requirement {
            id: "both.pass".into(),
            file: "p.md".into(),
            line: 1,
        },
        Requirement {
            id: "both.fail".into(),
            file: "p.md".into(),
            line: 2,
        },
        Requirement {
            id: "only.recorded".into(),
            file: "p.md".into(),
            line: 3,
        },
    ];
    let links = vec![
        Link::test("both.pass", "t.rs", 1, "b", "ok"),
        Link::recorded("both.pass", "m.qnt", 1, "quint", "val inv"),
        Link::test("both.fail", "t.rs", 2, "b", "bad"),
        Link::recorded("both.fail", "m.qnt", 2, "quint", "val inv2"),
        Link::recorded("only.recorded", "m.qnt", 3, "quint", "val inv3"),
    ];
    let mut junit = Junit::default();
    junit.add(
        "j.xml",
        r#"<testsuites><testsuite name="b"><testcase name="ok"/><testcase name="bad"><failure/></testcase></testsuite></testsuites>"#,
    );
    let entries = evaluate(&reqs, &links, Some(&junit));
    assert_eq!(entries[0].state, State::Failed);
    assert_eq!(entries[1].state, State::Satisfied);
    assert_eq!(entries[2].state, State::Recorded);
}

#[test]
fn issue_6_brace_globs_and_source_group_junit_omission() {
    let dir = TempDir::new().unwrap();
    for file in ["web/a.test.ts", "web/b.test.tsx", "web/c.js"] {
        let p = dir.path().join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "").unwrap();
    }
    assert_eq!(
        expand(dir.path(), &["web/**/*.test.ts{,x}".into()]).unwrap(),
        ["web/a.test.ts", "web/b.test.tsx"]
    );
    assert_eq!(
        expand(dir.path(), &["web/**/*.{ts,tsx}".into()]).unwrap(),
        ["web/a.test.ts", "web/b.test.tsx"]
    );
    // Unclosed brace falls back to literal pattern without panicking.
    let _ = expand(dir.path(), &["web/{unclosed".into()]).unwrap_err();

    let mut link = Link::path_test(
        "ui.missing",
        "web/missing.test.ts",
        1,
        "web/missing.test.ts",
        "case",
    );
    link.report_globs = vec!["junit-bun.xml".into()];
    let reqs = vec![Requirement {
        id: "ui.missing".into(),
        file: "p.md".into(),
        line: 1,
    }];

    // Non-empty matching report -> omitted file is no-evidence.
    let mut non_empty = Junit::default();
    non_empty.add(
        "ci/junit-bun.xml",
        r#"<testsuites><testsuite name="web/other.test.ts"><testcase name="ok"/></testsuite></testsuites>"#,
    );
    assert_eq!(
        evaluate(&reqs, std::slice::from_ref(&link), Some(&non_empty))[0].state,
        State::NoEvidence
    );

    // Empty matching report -> still not-evaluated.
    let mut empty = Junit::default();
    empty.add("ci/junit-bun.xml", r"<testsuites></testsuites>");
    assert_eq!(
        evaluate(&reqs, std::slice::from_ref(&link), Some(&empty))[0].state,
        State::NotEvaluated
    );

    // Absent matching report (only a different runner reported) -> still not-evaluated.
    let mut other = Junit::default();
    other.add(
        "ci/junit-rust.xml",
        r#"<testsuites><testsuite name="crate"><testcase name="ok"/></testsuite></testsuites>"#,
    );
    assert_eq!(
        evaluate(&reqs, &[link], Some(&other))[0].state,
        State::NotEvaluated
    );
}

#[test]
fn issue_5_carried_by_parse_and_check() {
    use anchr::carried::CarriedBy;
    use anchr::check::check_carried_by;

    let _ = CarriedBy::parse("c.json", "not json").unwrap_err();
    let (carried, findings) = CarriedBy::parse(
        "carried-by.json",
        r#"{"api.gateway": ["req.ok", "req.missing", "Bad_Id"], "worker": ["req.ok"]}"#,
    )
    .unwrap();
    assert_eq!(findings.len(), 1);
    assert!(findings[0].to_string().contains("malformed requirement id"));
    assert_eq!(carried.carriers_of("req.ok"), ["api.gateway", "worker"]);
    assert!(carried.carriers_of("req.none").is_empty());

    let reqs = vec![Requirement {
        id: "req.ok".into(),
        file: "p.md".into(),
        line: 1,
    }];
    let missing = check_carried_by(&reqs, &carried);
    assert_eq!(missing.len(), 1);
    assert!(
        missing[0]
            .to_string()
            .contains("carried-by element `api.gateway` names no requirement `req.missing`")
    );
}
