//! End to end: the built binary on a full-stack fixture project with real nextest and bun JUnit.

use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/project");
const CONFIG: &str = "pages = [\"docs/req.md\"]\nbaseline = \"baseline.txt\"\n\n[[source]]\nadapter = \"rust\"\nglobs = [\"src/**/*.rs\", \"tests/**/*.rs\"]\n";

struct Run {
    code: i32,
    out: String,
    err: String,
}

struct Project {
    dir: TempDir,
}

impl Project {
    /// The fixture crate, a config, and one page defining `gate.junit`, `gate.other` and the
    /// requirement `suite` with the cases `suite.one` and `suite.two`.
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        copy(Path::new(FIXTURE), dir.path());
        let project = Self { dir };
        project.write("anchr.toml", CONFIG);
        project.write(
            "docs/req.md",
            "r[gate.junit]\nThe gate writes a JUnit.\n\nr[gate.other]\nAnother.\n\nr[suite]\nA suite.\n\nr[suite.one]\nCase one.\n\nr[suite.two]\nCase two.\n",
        );
        project
    }

    fn from_fixture() -> Self {
        let dir = TempDir::new().unwrap();
        copy(Path::new(FIXTURE), dir.path());
        Self { dir }
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.dir.path().join(path)).unwrap()
    }

    /// Puts a `r[verify <id>]` line above the `#[test]` of `fn <name>` in `file`.
    fn link(&self, file: &str, name: &str, id: &str) {
        let text = self.read(file);
        let needle = format!("fn {name}(");
        let at = text
            .find(&needle)
            .unwrap_or_else(|| panic!("no fn {name} in {file}"));
        let line_start = text.get(..at).and_then(|s| s.rfind("#[test]")).unwrap();
        let mut edited = text.clone();
        edited.insert_str(line_start, &format!("// r[verify {id}]\n"));
        self.write(file, &edited);
    }

    fn anchr(&self, args: &[&str]) -> Run {
        let output = Command::new(env!("CARGO_BIN_EXE_anchr"))
            .args(args)
            .current_dir(self.dir.path())
            .output()
            .unwrap();
        Run {
            code: output.status.code().unwrap(),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The recorded JUnit without the case named `name`: the test was deleted.
fn without_case(xml: &str, name: &str) -> String {
    let pattern = format!("<testcase name=\"{name}\"");
    let kept: Vec<&str> = xml.lines().filter(|l| !l.contains(&pattern)).collect();
    assert!(
        kept.len() < xml.lines().count(),
        "no case {name} in the recorded JUnit"
    );
    kept.join("\n") + "\n"
}

fn baseline_all(project: &Project) {
    project.write(
        "baseline.txt",
        "gate.junit\ngate.other\nsuite.one\nsuite.two\n",
    );
}

#[test]
fn deleting_a_linked_test_is_no_evidence_and_restoring_it_passes() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    baseline_all(&project);
    project.write("baseline.txt", "gate.other\nsuite.one\nsuite.two\n");
    let junit = project.read("junit.xml");
    project.write("run.xml", &without_case(&junit, "probe::kept"));

    let deleted = project.anchr(&["evidence", "--junit", "run.xml"]);
    assert_eq!(deleted.code, 1, "{}{}", deleted.out, deleted.err);
    assert!(
        deleted
            .out
            .contains("gate.junit: no-evidence: ruex-a::integration probe::kept"),
        "{}",
        deleted.out
    );
    assert!(deleted.out.contains("no-evidence 1"), "{}", deleted.out);

    let restored = project.anchr(&["evidence", "--junit", "junit.xml"]);
    assert_eq!(restored.code, 0, "{}{}", restored.out, restored.err);
    assert!(restored.out.contains("satisfied 1"), "{}", restored.out);
}

#[test]
fn linked_test_that_failed_is_failed() {
    let project = Project::new();
    project.link("tests/probe.rs", "failing", "gate.junit");
    let run = project.anchr(&["evidence", "--junit", "junit.xml"]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(
        run.out
            .contains("gate.junit: failed: ruex-a::integration probe::failing"),
        "{}",
        run.out
    );
}

#[test]
fn linked_test_of_a_binary_no_junit_holds_is_not_evaluated_and_does_not_fail() {
    let project = Project::new();
    project.link("src/lib.rs", "unit_in_lib", "gate.junit");
    let run = project.anchr(&["evidence", "--junit", "junit-integration.xml"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("not-evaluated 1"), "{}", run.out);
}

#[test]
fn linked_test_the_run_skipped_is_not_evaluated() {
    let project = Project::new();
    project.link("tests/probe.rs", "ignored", "gate.junit");
    let run = project.anchr(&["evidence", "--junit", "junit.xml"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("not-evaluated 1"), "{}", run.out);
}

#[test]
fn every_kind_of_test_the_fixture_has_is_found_in_the_run() {
    let project = Project::new();
    for (file, name, id) in [
        ("tests/main.rs", "root_case", "gate.junit"),
        ("tests/probe.rs", "kept", "gate.other"),
        ("tests/probe.rs", "deep", "suite.one"),
        ("tests/sub/mod.rs", "in_sub", "suite.two"),
        ("tests/sub/leaf.rs", "in_leaf", "suite.two"),
        ("src/lib.rs", "unit_in_lib", "suite.two"),
        ("src/main.rs", "unit_in_bin", "suite.two"),
    ] {
        project.link(file, name, id);
    }
    let run = project.anchr(&["evidence", "--junit", "junit.xml"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("satisfied 4, failed 0"), "{}", run.out);
}

#[test]
fn junit_files_are_merged_so_one_that_ran_the_test_decides() {
    let project = Project::new();
    project.link("tests/probe.rs", "ignored", "gate.junit");
    let junit = project.read("junit.xml");
    project.write("ran.xml", &junit.replace(
        "<testcase name=\"probe::ignored\" classname=\"ruex-a::integration\" time=\"0.000\">\n            <skipped message=\"Skipped: test does not match the run-ignored option\"/>\n        </testcase>",
        "<testcase name=\"probe::ignored\" classname=\"ruex-a::integration\"/>",
    ));
    assert!(
        project
            .read("ran.xml")
            .contains("<testcase name=\"probe::ignored\" classname=\"ruex-a::integration\"/>")
    );
    let run = project.anchr(&["evidence", "--junit", "junit.xml", "ran.xml"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("satisfied 1"), "{}", run.out);
}

#[test]
fn malformed_junit_is_named_and_leaves_the_link_no_evidence() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    project.write("broken.xml", "<testsuites><testsuite name=\"x\">");
    let run = project.anchr(&["evidence", "--junit", "broken.xml"]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(
        run.out.contains("broken.xml: not well-formed JUnit"),
        "{}",
        run.out
    );
    assert!(run.out.contains("gate.junit: no-evidence"), "{}", run.out);
}

#[test]
fn evidence_refuses_to_run_with_no_junit_file() {
    let project = Project::new();
    let none = project.anchr(&["evidence"]);
    assert_eq!(none.code, 2, "{}{}", none.out, none.err);
    assert!(none.err.contains("no JUnit file"), "{}", none.err);
    let missing = project.anchr(&["evidence", "--junit", "nope.xml"]);
    assert_eq!(missing.code, 2);
    assert!(missing.err.contains("nope.xml"), "{}", missing.err);
}

#[test]
fn evidence_reads_the_junit_globs_of_the_config_when_none_is_given() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    project.write("anchr.toml", &format!("junit = [\"junit.xml\"]\n{CONFIG}"));
    let run = project.anchr(&["evidence"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("satisfied 1"), "{}", run.out);
}

#[test]
fn new_unlinked_requirement_fails_check_until_its_line_is_in_the_baseline() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    project.write("baseline.txt", "gate.other\nsuite.one\n");
    let failing = project.anchr(&["check"]);
    assert_eq!(failing.code, 1, "{}{}", failing.out, failing.err);
    assert_eq!(
        failing.out,
        "docs/req.md:13: requirement `suite.two` has no link and is not in the baseline\n"
    );
    project.write("baseline.txt", "gate.other\nsuite.one\nsuite.two\n");
    let passing = project.anchr(&["check"]);
    assert_eq!(passing.code, 0, "{}{}", passing.out, passing.err);
    assert_eq!(passing.out, "");
}

#[test]
fn linking_a_baselined_requirement_fails_check_until_its_line_is_removed() {
    let project = Project::new();
    baseline_all(&project);
    assert_eq!(project.anchr(&["check"]).code, 0);
    project.link("tests/probe.rs", "kept", "gate.junit");
    let failing = project.anchr(&["check"]);
    assert_eq!(failing.code, 1, "{}{}", failing.out, failing.err);
    assert_eq!(
        failing.out,
        "baseline.txt:1: baseline line `gate.junit` is linked now: remove it\n"
    );
    project.write("baseline.txt", "gate.other\nsuite.one\nsuite.two\n");
    assert_eq!(project.anchr(&["check"]).code, 0);
}

#[test]
fn baseline_line_that_names_no_requirement_fails_check() {
    let project = Project::new();
    baseline_all(&project);
    project.write(
        "baseline.txt",
        "gate.junit\ngate.other\nsuite.one\nsuite.two\ngone.away\n",
    );
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 1);
    assert_eq!(
        run.out,
        "baseline.txt:5: baseline line `gone.away` names no requirement\n"
    );
}

#[test]
fn marker_above_a_blank_line_a_string_or_a_macro_is_a_finding() {
    let project = Project::new();
    baseline_all(&project);
    project.write(
        "tests/probe.rs",
        "// r[verify gate.junit]\n\n#[test]\nfn blank() {}\n// r[verify gate.junit]\nconst S: &str = \"x\";\n// r[verify gate.junit]\ncases! {\n    one,\n}\n",
    );
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    let lines: Vec<&str> = run.out.lines().collect();
    assert_eq!(lines.len(), 3, "{}", run.out);
    assert!(
        lines[0].starts_with("tests/probe.rs:1: ") && lines[0].contains("a blank line"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].starts_with("tests/probe.rs:5: ") && lines[1].contains("const S"),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].starts_with("tests/probe.rs:7: ") && lines[2].contains("cases! {"),
        "{}",
        lines[2]
    );
}

#[test]
fn marker_inside_a_string_literal_is_no_marker() {
    let project = Project::new();
    baseline_all(&project);
    project.write(
        "tests/probe.rs",
        "const S: &str = \"\n// r[verify gate.junit]\n\";\n#[test]\nfn kept() {}\n",
    );
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn duplicate_id_across_two_pages_fails_check() {
    let project = Project::new();
    project.write("anchr.toml", &CONFIG.replace("docs/req.md", "docs/*.md"));
    baseline_all(&project);
    project.write("docs/z-more.md", "r[gate.other]\nAgain.\n");
    fs::remove_file(project.dir.path().join("docs/requirements.md")).unwrap();
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 1);
    assert_eq!(
        run.out,
        "docs/z-more.md:1: requirement `gate.other` is already defined at docs/req.md:4\n"
    );
}

#[test]
fn link_to_an_id_no_page_defines_fails_check() {
    let project = Project::new();
    baseline_all(&project);
    project.link("tests/probe.rs", "kept", "gate.nowhere");
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 1);
    assert_eq!(
        run.out,
        "tests/probe.rs:1: `r[verify gate.nowhere]` names no requirement\n"
    );
}

#[test]
fn link_to_a_requirement_with_cases_fails_check() {
    let project = Project::new();
    baseline_all(&project);
    project.write("baseline.txt", "gate.junit\ngate.other\nsuite.one\n");
    project.link("tests/probe.rs", "kept", "suite");
    project.link("tests/probe.rs", "failing", "suite.two");
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 1, "{}", run.out);
    assert!(
        run.out.contains(
            "`r[verify suite]` names a requirement with cases: link suite.one, suite.two"
        ),
        "{}",
        run.out
    );
}

#[test]
fn report_json_counts_the_cases_and_names_the_page_of_each_requirement() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    project.link("tests/probe.rs", "failing", "suite.one");
    let run = project.anchr(&["report", "--json", "--junit", "junit.xml"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let report: serde_json::Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(report["counts"]["satisfied"], 1);
    assert_eq!(report["counts"]["failed"], 1);
    assert_eq!(report["counts"]["unlinked"], 2);
    let gate = report["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "gate.junit")
        .unwrap();
    assert_eq!(gate["file"], "docs/req.md");
    assert_eq!(gate["state"], "satisfied");
    assert_eq!(gate["links"][0]["test"]["binary"], "ruex-a::integration");
    assert_eq!(gate["links"][0]["test"]["name"], "probe::kept");
    let suite = report["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "suite")
        .unwrap();
    assert_eq!(suite["state"], "failed");
}

#[test]
fn report_without_a_junit_counts_a_linked_requirement_not_evaluated() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    let run = project.anchr(&["report"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(
        run.out.starts_with(
            "satisfied 0\nfailed 0\nno-evidence 0\nnot-evaluated 1\nrecorded 0\nunlinked 3\n"
        ),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("unlinked suite.two (docs/req.md:13)"),
        "{}",
        run.out
    );
}

#[test]
fn baseline_command_writes_the_unlinked_requirements_sorted() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    let run = project.anchr(&["baseline"]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert_eq!(
        project.read("baseline.txt"),
        "gate.other\nsuite.one\nsuite.two\n"
    );
    assert_eq!(project.anchr(&["check"]).code, 0);
}

#[test]
fn baseline_command_writes_a_grown_list_as_well() {
    let project = Project::new();
    project.write("baseline.txt", "gate.other\n");
    assert_eq!(project.anchr(&["baseline"]).code, 0);
    assert_eq!(
        project.read("baseline.txt"),
        "gate.junit\ngate.other\nsuite.one\nsuite.two\n"
    );
}

#[test]
fn a_glob_that_matches_nothing_is_a_usage_error_not_a_pass() {
    let project = Project::new();
    project.write("anchr.toml", &CONFIG.replace("docs/req.md", "docz/*.md"));
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 2);
    assert!(
        run.err.contains("glob `docz/*.md` matches no file"),
        "{}",
        run.err
    );
}

#[test]
fn missing_config_and_unknown_flags_are_usage_errors() {
    let project = Project::new();
    fs::remove_file(project.dir.path().join("anchr.toml")).unwrap();
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 2);
    assert!(run.err.contains("anchr.toml"), "{}", run.err);
    assert_eq!(project.anchr(&["check", "--nope"]).code, 2);
    assert_eq!(project.anchr(&["--version"]).code, 0);
    assert_eq!(project.anchr(&["--help"]).code, 0);
}

#[test]
fn config_flag_names_another_config_and_its_directory_is_the_root() {
    let project = Project::new();
    baseline_all(&project);
    let elsewhere = Project {
        dir: TempDir::new().unwrap(),
    };
    let config = project.dir.path().join("anchr.toml");
    let run = elsewhere.anchr(&["check", "--config", config.to_str().unwrap()]);
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn baseline_command_creates_the_directory_of_the_baseline() {
    let project = Project::new();
    project.write(
        "anchr.toml",
        &CONFIG.replace("baseline.txt", "just/anchr/baseline.txt"),
    );
    assert_eq!(project.anchr(&["baseline"]).code, 0);
    assert_eq!(
        project.read("just/anchr/baseline.txt"),
        "gate.junit\ngate.other\nsuite.one\nsuite.two\n"
    );
}

#[test]
fn junit_globs_that_match_nothing_fail_evidence_and_leave_report_unevaluated() {
    let project = Project::new();
    project.link("tests/probe.rs", "kept", "gate.junit");
    project.write(
        "anchr.toml",
        &format!("junit = [\"target/**/junit.xml\"]\n{CONFIG}"),
    );
    let evidence = project.anchr(&["evidence"]);
    assert_eq!(evidence.code, 2, "{}{}", evidence.out, evidence.err);
    assert!(
        evidence
            .err
            .contains("glob `target/**/junit.xml` matches no file"),
        "{}",
        evidence.err
    );
    let report = project.anchr(&["report"]);
    assert_eq!(report.code, 0, "{}{}", report.out, report.err);
    assert!(report.out.contains("not-evaluated 1"), "{}", report.out);
}

#[test]
fn typescript_adapter_evaluates_bun_test_and_playwright_junits() {
    let dir = TempDir::new().unwrap();
    let project = Project { dir };
    project.write(
        "anchr.toml",
        r#"pages = ["docs/*.md"]
baseline = "baseline.txt"

[[source]]
adapter = "typescript"
globs = ["web/**/*.test.ts", "e2e/**/*.spec.ts"]
"#,
    );
    project.write(
        "docs/req.md",
        r"r[web.top]
Top-level bun test.

r[web.nested]
Nested bun test.

r[web.deleted]
Deleted bun test.

r[e2e.login]
Playwright login.

r[e2e.bad]
Playwright failing test.
",
    );
    project.write(
        "web/tests/app.test.ts",
        r#"import { describe, test } from "bun:test";

// r[verify web.top]
test("renders home", () => {});

describe("auth", () => {
  describe("session", () => {
    // r[verify web.nested]
    test("refreshes token", () => {});

    // r[verify web.deleted]
    test("was removed", () => {});
  });
});
"#,
    );
    project.write(
        "e2e/login.spec.ts",
        r#"import { test } from "@playwright/test";

test.describe("Login", () => {
  // r[verify e2e.login]
  test("signs in", async ({ page }) => {});

  // r[verify e2e.bad]
  test("rejects bad password", async ({ page }) => {});
});
"#,
    );
    project.write(
        "bun-junit.xml",
        r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="bun test">
  <testsuite name="tests/app.test.ts" file="tests/app.test.ts">
    <testcase name="renders home" classname="" />
    <testsuite name="auth" file="tests/app.test.ts">
      <testsuite name="session" file="tests/app.test.ts">
        <testcase name="refreshes token" classname="session &gt; auth" />
      </testsuite>
    </testsuite>
  </testsuite>
</testsuites>
"#,
    );
    project.write(
        "pw-junit.xml",
        r#"<testsuites>
  <testsuite name="login.spec.ts" hostname="chromium">
    <testcase name="[chromium] › Login › signs in" classname="login.spec.ts" />
    <testcase name="[chromium] › Login › rejects bad password" classname="login.spec.ts">
      <failure message="expected 401" />
    </testcase>
  </testsuite>
</testsuites>
"#,
    );

    let check = project.anchr(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);

    let ev = project.anchr(&["evidence", "--junit", "bun-junit.xml", "pw-junit.xml"]);
    assert_eq!(ev.code, 1, "{}{}", ev.out, ev.err);
    assert!(
        ev.out.contains(
            "web.deleted: no-evidence: web/tests/app.test.ts auth › session › was removed"
        ),
        "{}",
        ev.out
    );
    assert!(
        ev.out
            .contains("e2e.bad: failed: e2e/login.spec.ts Login › rejects bad password"),
        "{}",
        ev.out
    );
    assert!(
        ev.out.contains(
            "satisfied 3, failed 1, no-evidence 1, not-evaluated 0, recorded 0, unlinked 0"
        ),
        "{}",
        ev.out
    );
}

#[test]
fn typescript_marker_above_nothing_fails_check() {
    let dir = TempDir::new().unwrap();
    let project = Project { dir };
    project.write(
        "anchr.toml",
        r#"pages = ["docs/*.md"]
baseline = "baseline.txt"

[[source]]
adapter = "typescript"
globs = ["tests/*.test.ts"]
"#,
    );
    project.write("docs/req.md", "r[ts.one]\nOne.\n");
    project.write("baseline.txt", "ts.one\n");
    project.write(
        "tests/a.test.ts",
        "// r[verify ts.one]\n\ntest(\"x\", () => {});\n",
    );
    let check = project.anchr(&["check"]);
    assert_eq!(check.code, 1, "{}{}", check.out, check.err);
    assert!(
        check.out.contains("a blank line, not a test"),
        "{}",
        check.out
    );
}

#[test]
fn recorded_state_and_proof_adapters_work_end_to_end() {
    let dir = TempDir::new().unwrap();
    let project = Project { dir };
    project.write(
        "anchr.toml",
        r#"pages = ["docs/*.md"]
baseline = "baseline.txt"

[[source]]
adapter = "quint"
globs = ["specs/*.qnt"]

[[source]]
adapter = "tla"
globs = ["specs/*.tla", "specs/*.cfg"]

[[source]]
adapter = "typespec"
globs = ["api/*.tsp"]

[[source]]
adapter = "mjs"
globs = ["scripts/*.mjs"]

[[source]]
adapter = "shell"
globs = ["scripts/*.sh"]
case-words = ["check_case"]
"#,
    );
    project.write(
        "docs/req.md",
        r"r[proof.quint]
Quint invariant.

r[proof.tla.def]
TLA+ definition.

r[proof.tla.cfg]
TLA+ cfg header.

r[proof.tsp.op]
TypeSpec op.

r[proof.tsp.model]
TypeSpec model.

r[proof.mjs]
MJS brace block.

r[proof.shell]
Shell case line.
",
    );
    project.write(
        "specs/bank.qnt",
        "module bank {\n  // r[verify proof.quint]\n  val non_negative = true\n}\n",
    );
    project.write(
        "specs/Bank.tla",
        "\\* r[verify proof.tla.def]\nTypeOK == TRUE\n",
    );
    project.write(
        "specs/Bank.cfg",
        "\\* r[verify proof.tla.cfg]\n\nSPECIFICATION Spec\n",
    );
    project.write(
        "api/main.tsp",
        "// r[verify proof.tsp.op]\n@post\nop create(): void;\n\n// r[verify proof.tsp.model]\nmodel Item {}\n",
    );
    project.write(
        "scripts/verify.mjs",
        "// r[verify proof.mjs]\n{\n  console.log('ok');\n}\n",
    );
    project.write(
        "scripts/smoke.sh",
        "# r[verify proof.shell]\ncheck_case \"works\"\n",
    );
    project.write("empty.xml", "<testsuites></testsuites>\n");

    let check = project.anchr(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);

    let ev = project.anchr(&["evidence", "--junit", "empty.xml"]);
    assert_eq!(ev.code, 0, "{}{}", ev.out, ev.err);
    assert_eq!(
        ev.out.trim(),
        "satisfied 0, failed 0, no-evidence 0, not-evaluated 0, recorded 7, unlinked 0"
    );

    let rep = project.anchr(&["report", "--json"]);
    assert_eq!(rep.code, 0, "{}{}", rep.out, rep.err);
    let json: serde_json::Value = serde_json::from_str(&rep.out).unwrap();
    assert_eq!(json["counts"]["recorded"], 7);

    // Deleting a declaration under a marker fails `anchr check`.
    project.write(
        "specs/bank.qnt",
        "module bank {\n  // r[verify proof.quint]\n}\n",
    );
    let broken = project.anchr(&["check"]);
    assert_eq!(broken.code, 1, "{}{}", broken.out, broken.err);
    assert!(
        broken
            .out
            .contains("specs/bank.qnt:2: `r[verify proof.quint]`"),
        "{}",
        broken.out
    );
}

#[test]
fn shell_adapter_without_case_words_is_a_config_error() {
    let dir = TempDir::new().unwrap();
    let project = Project { dir };
    project.write(
        "anchr.toml",
        "pages = [\"docs/*.md\"]\nbaseline = \"baseline.txt\"\n\n[[source]]\nadapter = \"shell\"\nglobs = [\"scripts/*.sh\"]\n",
    );
    let run = project.anchr(&["check"]);
    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("case-words"), "{}", run.err);
}

#[test]
fn baseline_command_reports_error_when_target_is_read_only() {
    let project = Project::new();
    project.write("baseline.txt", "");
    let path = project.dir.path().join("baseline.txt");
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();
    let run = project.anchr(&["baseline"]);
    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("cannot write"), "{}", run.err);
}

#[test]
fn fullstack_fixture_links_backend_frontend_specs_models_and_scripts() {
    let project = Project::from_fixture();
    project.link("tests/probe.rs", "kept", "backend.kept");
    project.link("src/lib.rs", "unit_in_lib", "backend.unit");

    let check = project.anchr(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);

    let ev = project.anchr(&["evidence"]);
    assert_eq!(ev.code, 0, "{}{}", ev.out, ev.err);
    assert_eq!(
        ev.out.trim(),
        "satisfied 9, failed 0, no-evidence 0, not-evaluated 0, recorded 7, unlinked 0"
    );

    let rep = project.anchr(&["report", "--json"]);
    assert_eq!(rep.code, 0, "{}{}", rep.out, rep.err);
    let json: serde_json::Value = serde_json::from_str(&rep.out).unwrap();
    assert_eq!(json["counts"]["satisfied"], 9);
    assert_eq!(json["counts"]["recorded"], 7);
    assert_eq!(json["counts"]["unlinked"], 0);

    // `anchr preview` writes standalone HTML with status badges and test links.
    let prev = project.anchr(&["preview", "--out", "out/preview.html"]);
    assert_eq!(prev.code, 0, "{}{}", prev.out, prev.err);
    assert!(prev.out.contains("preview: wrote out/preview.html"));
    let html = project.read("out/preview.html");
    assert!(html.contains("data-state=\"satisfied\""), "{html}");
    assert!(html.contains("data-state=\"recorded\""), "{html}");
    assert!(html.contains("backend.kept"), "{html}");
    assert!(html.contains("tests/probe.rs"), "{html}");

    let stdout_prev = project.anchr(&["preview"]);
    assert_eq!(
        stdout_prev.code, 0,
        "{}{}",
        stdout_prev.out, stdout_prev.err
    );
    assert!(stdout_prev.out.contains("<!doctype html>"));

    // With `[forge]` configured, file locations become clickable links on the configured or
    // overridden `--branch`.
    let cfg = project.read("anchr.toml");
    project.write(
        "anchr.toml",
        &format!("{cfg}\n[forge]\nurl = \"https://github.com/acme/ledger\"\nbranch = \"main\"\n"),
    );
    let linked_main = project.anchr(&["preview"]);
    assert_eq!(linked_main.code, 0, "{}", linked_main.err);
    assert!(
        linked_main
            .out
            .contains("href=\"https://github.com/acme/ledger/blob/main/tests/probe.rs#L"),
        "{}",
        linked_main.out
    );
    let linked_pr = project.anchr(&["preview", "--branch", "feat/pr-42"]);
    assert_eq!(linked_pr.code, 0, "{}", linked_pr.err);
    assert!(
        linked_pr
            .out
            .contains("href=\"https://github.com/acme/ledger/blob/feat/pr-42/tests/probe.rs#L"),
        "{}",
        linked_pr.out
    );
}

// r[verify cli.mdbook]
#[test]
fn mdbook_preprocessor_supports_html_and_transforms_chapters() {
    let project = Project::from_fixture();
    project.link("tests/probe.rs", "kept", "backend.kept");
    project.link("src/lib.rs", "unit_in_lib", "backend.unit");

    assert_eq!(project.anchr(&["mdbook", "supports", "html"]).code, 0);
    assert_eq!(
        project
            .anchr(&["mdbook", "--junit", "junit.xml", "supports", "html"])
            .code,
        0
    );
    assert_eq!(project.anchr(&["mdbook", "supports", "pdf"]).code, 1);

    let root = project.dir.path().to_str().unwrap();
    let content = project.read("docs/requirements.md");
    let payload = serde_json::json!([
        {
            "root": root,
            "renderer": "html",
            "config": {
                "preprocessor": {
                    "anchr": {
                        "config": "anchr.toml",
                        "junit": ["junit.xml", "ui/junit-bun.xml", "ui/junit-playwright.xml"]
                    }
                }
            }
        },
        {
            "sections": [
                {
                    "Chapter": {
                        "name": "Requirements",
                        "content": content,
                        "sub_items": [
                            {
                                "Chapter": {
                                    "name": "Sub",
                                    "content": "r[backend.unit]\nUnit prose.\n",
                                    "sub_items": []
                                }
                            }
                        ]
                    }
                }
            ]
        }
    ]);

    let mut child = Command::new(env!("CARGO_BIN_EXE_anchr"))
        .args(["mdbook"])
        .current_dir(project.dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let book: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let rendered = book["sections"][0]["Chapter"]["content"].as_str().unwrap();
    assert!(rendered.contains("<style>"), "{rendered}");
    assert!(
        rendered.contains("id=\"backend.kept\" data-state=\"satisfied\""),
        "{rendered}"
    );
    assert!(
        rendered.contains("id=\"model.quint.non-negative\" data-state=\"recorded\""),
        "{rendered}"
    );
    assert!(rendered.contains("doc.fenced-example"), "{rendered}");
    let sub = book["sections"][0]["Chapter"]["sub_items"][0]["Chapter"]["content"]
        .as_str()
        .unwrap();
    assert!(
        sub.contains("id=\"backend.unit\" data-state=\"satisfied\""),
        "{sub}"
    );
}

// r[verify cli.junit-paths]
#[test]
fn junit_flag_accepts_external_directory_and_glob_anywhere_on_disk() {
    let project = Project::from_fixture();
    project.link("tests/probe.rs", "kept", "backend.kept");
    project.link("src/lib.rs", "unit_in_lib", "backend.unit");

    // Copy all three JUnit files to an external artifact directory outside the repo.
    let artifacts = TempDir::new().unwrap();
    let nested = artifacts.path().join("ci/sub");
    fs::create_dir_all(&nested).unwrap();
    fs::write(artifacts.path().join("rust.xml"), project.read("junit.xml")).unwrap();
    fs::write(artifacts.path().join("notes.txt"), "ignored").unwrap();
    fs::write(nested.join("bun.xml"), project.read("ui/junit-bun.xml")).unwrap();
    fs::write(
        nested.join("pw.xml"),
        project.read("ui/junit-playwright.xml"),
    )
    .unwrap();
    fs::write(
        nested.join("xunit.xml"),
        project.read("dotnet/junit-xunit.xml"),
    )
    .unwrap();
    fs::write(
        nested.join("nunit.xml"),
        project.read("dotnet/junit-nunit.xml"),
    )
    .unwrap();

    // Passing the external directory recursively loads all XML files.
    let by_dir = project.anchr(&["evidence", "--junit", artifacts.path().to_str().unwrap()]);
    assert_eq!(by_dir.code, 0, "{}{}", by_dir.out, by_dir.err);
    assert_eq!(
        by_dir.out.trim(),
        "satisfied 9, failed 0, no-evidence 0, not-evaluated 0, recorded 7, unlinked 0"
    );

    // Passing an external glob also works.
    let glob_arg = format!("{}/**/*.xml", artifacts.path().display());
    let by_glob = project.anchr(&["evidence", "--junit", &glob_arg]);
    assert_eq!(by_glob.code, 0, "{}{}", by_glob.out, by_glob.err);
    assert_eq!(
        by_glob.out.trim(),
        "satisfied 9, failed 0, no-evidence 0, not-evaluated 0, recorded 7, unlinked 0"
    );

    // Empty directory or non-matching glob is a clear usage error (exit 2).
    let empty_dir = TempDir::new().unwrap();
    let err_dir = project.anchr(&["evidence", "--junit", empty_dir.path().to_str().unwrap()]);
    assert_eq!(err_dir.code, 2, "{}{}", err_dir.out, err_dir.err);
    assert!(err_dir.err.contains("contains no `.xml` files"));

    let bad_glob = format!("{}/*.xml", empty_dir.path().display());
    let err_glob = project.anchr(&["evidence", "--junit", &bad_glob]);
    assert_eq!(err_glob.code, 2, "{}{}", err_glob.out, err_glob.err);
    assert!(err_glob.err.contains("matches no file"));
}

#[test]
fn csharp_xunit_and_nunit_real_junit_states() {
    let project = Project::from_fixture();
    project.write(
        "anchr.toml",
        "pages = [\"docs/cs.md\"]\njunit = [\"dotnet/junit-xunit.xml\", \"dotnet/junit-nunit.xml\"]\nsources = [\"dotnet/**/*.cs\"]\n",
    );
    project.write(
        "docs/cs.md",
        "#### `cs.x.pass`\nPass.\n\n#### `cs.x.theory`\nTheory.\n\n#### `cs.x.skip`\nSkip.\n\n#### `cs.x.fail`\nFail.\n\n#### `cs.n.pass`\nPass.\n\n#### `cs.n.param`\nParam.\n\n#### `cs.n.skip`\nSkip.\n\n#### `cs.n.fail`\nFail.\n\n#### `cs.n.nested`\nNested.\n",
    );
    project.write(
        "dotnet/XunitTests.cs",
        r#"namespace Ledger.Xunit;
public class AccountTests
{
    // r[verify cs.x.pass]
    [Fact]
    public void KeepsBalance() {}

    // r[verify cs.x.theory]
    [Theory]
    [InlineData(1)]
    public void RejectsNegativeAmounts(int amount) {}

    // r[verify cs.x.skip]
    [Fact(Skip = "pending")]
    public void SkippedCase() {}

    // r[verify cs.x.fail]
    [Fact]
    public void FailingCase() {}
}
"#,
    );
    project.write(
        "dotnet/NunitTests.cs",
        r#"namespace Ledger.Nunit;
public class SettlementTests
{
    // r[verify cs.n.pass]
    [Test]
    public void SettlesCleanly() {}

    // r[verify cs.n.param]
    [TestCase(1)]
    public void ValidatesBatchSize(int size) {}

    // r[verify cs.n.skip]
    [Test]
    [Ignore("pending")]
    public void IgnoredCase() {}

    // r[verify cs.n.fail]
    [Test]
    public void FailingCase() {}

    public class Nested
    {
        // r[verify cs.n.nested]
        [Test]
        public void DeepAuditCheck() {}
    }
}
"#,
    );

    let check = project.anchr(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);

    let ev = project.anchr(&["evidence"]);
    assert_eq!(ev.code, 1, "{}{}", ev.out, ev.err);
    assert!(
        ev.out
            .contains("cs.x.fail: failed: Ledger.Xunit.AccountTests FailingCase"),
        "{}",
        ev.out
    );
    assert!(
        ev.out
            .contains("cs.n.fail: failed: Ledger.Nunit.SettlementTests FailingCase"),
        "{}",
        ev.out
    );
    assert!(
        ev.out.contains(
            "satisfied 5, failed 2, no-evidence 0, not-evaluated 2, recorded 0, unlinked 0"
        ),
        "{}",
        ev.out
    );
}

#[test]
fn issue_5_and_6_end_to_end_likec4_and_source_group_junit() {
    let project = Project::from_fixture();
    project.write(
        "anchr.toml",
        r#"pages = ["docs/req.md"]
sources = ["architecture/**/*.c4"]

[[source]]
globs = ["ui/tests/**/*.test.ts{,x}"]
junit = ["ui/junit-bun.xml"]
"#,
    );
    project.write(
        "docs/req.md",
        "#### `ui.present`\nPresent.\n\n#### `ui.omitted`\nOmitted.\n\n#### `arch.unlinked`\nCarried but unlinked.\n",
    );
    project.write(
        "ui/tests/app.test.ts",
        "// r[verify ui.present]\ntest('renders status', () => {});\n",
    );
    project.write(
        "ui/tests/omitted.test.tsx",
        "// r[verify ui.omitted]\ntest('never ran', () => {});\n",
    );
    project.write(
        "ui/junit-bun.xml",
        r#"<testsuites><testsuite name="ui/tests/app.test.ts"><testcase name="renders status"/></testsuite></testsuites>"#,
    );
    project.write(
        "architecture/ledger.c4",
        r"specification { element webapp }
model {
  web = webapp 'Web' {
    // r[verify ui.omitted]
    frontend = webapp 'Frontend' {
      metadata {
        requirements ['arch.unlinked', 'no.such.req']
      }
    }
  }
}
",
    );

    // Unknown requirement id in .c4 fails `anchr check` with exact file:line.
    let bad_check = project.anchr(&["check"]);
    assert_eq!(bad_check.code, 1, "{}{}", bad_check.out, bad_check.err);
    assert!(
        bad_check
            .out
            .contains("architecture/ledger.c4:7: LikeC4 element `web.frontend` names no requirement `no.such.req`"),
        "{}",
        bad_check.out
    );

    // Fix .c4; omitted file from non-empty source-group JUnit fails `evidence` as no-evidence.
    project.write(
        "architecture/ledger.c4",
        r"specification { element webapp }
model {
  web = webapp 'Web' {
    // r[verify ui.omitted]
    frontend = webapp 'Frontend' {
      metadata {
        requirements ['arch.unlinked']
      }
    }
  }
}
",
    );
    let ev = project.anchr(&["evidence"]);
    assert_eq!(ev.code, 1, "{}{}", ev.out, ev.err);
    assert!(
        ev.out
            .contains("ui.omitted: no-evidence: ui/tests/omitted.test.tsx never ran"),
        "{}",
        ev.out
    );

    // Report (text + JSON) and preview surface `carried-by` elements from `.c4`.
    let rep_text = project.anchr(&["report"]);
    assert_eq!(rep_text.code, 0, "{}", rep_text.err);
    assert!(
        rep_text.out.contains("carried-by web.frontend"),
        "{}",
        rep_text.out
    );

    let rep_json = project.anchr(&["report", "--json"]);
    assert_eq!(rep_json.code, 0, "{}", rep_json.err);
    let json: serde_json::Value = serde_json::from_str(&rep_json.out).unwrap();
    let reqs = json["requirements"].as_array().unwrap();
    assert_eq!(reqs[0]["id"], "arch.unlinked");
    assert_eq!(reqs[0]["carried-by"], serde_json::json!(["web.frontend"]));

    let prev = project.anchr(&["preview"]);
    assert_eq!(prev.code, 0, "{}", prev.err);
    assert!(
        prev.out.contains("carried by: web.frontend"),
        "{}",
        prev.out
    );
}
