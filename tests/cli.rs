//! End to end: the built binary on a project whose Rust tests and nextest JUnit are real.
//!
//! The fixture crate in `tests/fixtures/rust-project` was run with `cargo nextest run`, and its
//! `junit.xml` is what nextest wrote. A test is "deleted" by dropping its case from that file.

use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rust-project");
const CONFIG: &str = "pages = [\"docs/*.md\"]\nbaseline = \"baseline.txt\"\n\n[[source]]\nadapter = \"rust\"\nglobs = [\"src/**/*.rs\", \"tests/**/*.rs\"]\n";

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
        let line_start = text[..at].rfind("#[test]").unwrap();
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
    baseline_all(&project);
    project.write("docs/z-more.md", "r[gate.other]\nAgain.\n");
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
        run.out
            .starts_with("satisfied 0\nfailed 0\nno-evidence 0\nnot-evaluated 1\nunlinked 3\n"),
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
    project.write("anchr.toml", &CONFIG.replace("docs/*.md", "docz/*.md"));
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
