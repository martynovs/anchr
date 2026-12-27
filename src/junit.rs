//! Reading a runner's JUnit XML: which tests ran, and how each ended.

use std::collections::{HashMap, HashSet};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// How a test ended in one JUnit file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
}

/// What the JUnit files given to a run say about one test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    /// A file ran it: it passed, or it failed in some file.
    Ran(Outcome),
    /// Every file that holds it holds it skipped.
    Skipped,
    /// No file holds the test, but a file holds its suite, or a file is malformed.
    SuiteOnly,
    /// No file holds the test or its suite.
    Absent,
}

/// The tests of every JUnit file given to a run, merged: a test is judged by the files that ran it.
#[derive(Debug, Default)]
pub struct Junit {
    suites: HashSet<String>,
    cases: HashMap<(String, String), Vec<Outcome>>,
    /// The files that could not be read as JUnit.
    pub malformed: Vec<String>,
}

impl Junit {
    /// Adds the file `name` with the text `xml`. A file that is not JUnit adds nothing and is
    /// listed in `malformed`.
    pub fn add(&mut self, name: &str, xml: &str) {
        match parse(xml) {
            Ok(file) => {
                self.suites.extend(file.suites);
                for (key, outcome) in file.cases {
                    self.cases.entry(key).or_default().push(outcome);
                }
            }
            Err(_) => self.malformed.push(name.to_string()),
        }
    }

    pub fn lookup(&self, suite: &str, test: &str) -> Lookup {
        if let Some(outcomes) = self.cases.get(&(suite.to_string(), test.to_string())) {
            return outcome_of(outcomes);
        }
        if self.suites.contains(suite) || !self.malformed.is_empty() {
            Lookup::SuiteOnly
        } else {
            Lookup::Absent
        }
    }

    /// Looks up a test whose suite is a file path (e.g. `web/e2e/login.spec.ts`), matching the
    /// longest `/` boundary suffix present in the JUnit (so `bun test` run in a subdirectory or
    /// Playwright with `testDir` matches its suite).
    pub fn lookup_path(&self, file_path: &str, test: &str) -> Lookup {
        let normalized = file_path.replace('\\', "/");
        let candidates = path_suffixes(&normalized);
        for candidate in &candidates {
            if let Some(outcomes) = self
                .cases
                .get(&((*candidate).to_string(), test.to_string()))
            {
                return outcome_of(outcomes);
            }
        }
        if candidates.iter().any(|c| self.suites.contains(*c)) || !self.malformed.is_empty() {
            Lookup::SuiteOnly
        } else {
            Lookup::Absent
        }
    }
}

fn outcome_of(outcomes: &[Outcome]) -> Lookup {
    if outcomes.contains(&Outcome::Failed) {
        return Lookup::Ran(Outcome::Failed);
    }
    if outcomes.contains(&Outcome::Passed) {
        return Lookup::Ran(Outcome::Passed);
    }
    Lookup::Skipped
}

/// All path suffixes of `path` at `/` boundaries, longest first.
fn path_suffixes(path: &str) -> Vec<&str> {
    let mut out = vec![path];
    for (idx, c) in path.char_indices() {
        if c == '/'
            && let Some(suffix) = path.get(idx + 1..)
            && !suffix.is_empty()
        {
            out.push(suffix);
        }
    }
    out
}

#[derive(Default)]
struct File {
    suites: HashSet<String>,
    cases: Vec<((String, String), Outcome)>,
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
}

#[derive(Default)]
struct Parser {
    file: File,
    /// The names of the `testsuite` elements around the reader.
    suites: Vec<String>,
    /// The open `testcase`: `(nearest_suite, name, outcome)`.
    case: Option<(String, String, Outcome)>,
    root_seen: bool,
}

impl Parser {
    fn open(&mut self, element: &BytesStart<'_>) {
        match element.local_name().as_ref() {
            "testsuites" => self.root_seen = true,
            "testsuite" => {
                self.root_seen = true;
                let name = attribute(element, "name")
                    .unwrap_or_default()
                    .replace('\\', "/");
                self.file.suites.insert(name.clone());
                self.suites.push(name);
            }
            "testcase" => {
                let suite = self
                    .suites
                    .last()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .or_else(|| attribute(element, "classname"))
                    .unwrap_or_default()
                    .replace('\\', "/");
                let name = attribute(element, "name").unwrap_or_default();
                self.case = Some((suite, name, Outcome::Passed));
            }
            "failure" | "error" => {
                if let Some((_, _, outcome)) = &mut self.case {
                    *outcome = Outcome::Failed;
                }
            }
            "skipped" => {
                if let Some((_, _, outcome @ Outcome::Passed)) = &mut self.case {
                    *outcome = Outcome::Skipped;
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "testsuite" => {
                self.suites.pop();
            }
            "testcase" => {
                if let Some((suite, case_name, outcome)) = self.case.take() {
                    self.file
                        .cases
                        .push(((suite.clone(), case_name.clone()), outcome));
                    // Playwright with `includeProjectInTestName`: `[chromium] › ...`
                    if let Some(stripped) = strip_project_prefix(&case_name) {
                        self.file
                            .cases
                            .push(((suite.clone(), stripped.to_string()), outcome));
                    }
                    // Nested `<testsuite>` (e.g. bun test's file -> describe -> describe -> case):
                    // also index under the outermost suite with nested suite names joined by ` › `.
                    if let Some((outer, nested)) = self.suites.split_first()
                        && !nested.is_empty()
                    {
                        let mut parts: Vec<&str> = nested.iter().map(String::as_str).collect();
                        parts.push(&case_name);
                        self.file
                            .cases
                            .push(((outer.clone(), parts.join(" › ")), outcome));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Strips a leading `[project] › ` prefix Playwright adds when `includeProjectInTestName` is on.
fn strip_project_prefix(name: &str) -> Option<&str> {
    let rest = name.strip_prefix('[')?;
    let (_, after) = rest.split_once("] › ")?;
    Some(after)
}

fn parse(xml: &str) -> Result<File, String> {
    let mut reader = Reader::from_str(xml);
    let mut parser = Parser::default();
    let mut depth = 0_usize;
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => break,
            Event::Start(e) => {
                depth += 1;
                parser.open(&e);
            }
            Event::Empty(e) => {
                parser.open(&e);
                parser.close(e.local_name().as_ref());
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                parser.close(e.local_name().as_ref());
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("an element is not closed".to_string());
    }
    if !parser.root_seen {
        return Err("no testsuite element".to_string());
    }
    Ok(parser.file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEXTEST: &str = include_str!("../tests/fixtures/rust-project/junit.xml");

    fn junit(xml: &str) -> Junit {
        let mut junit = Junit::default();
        junit.add("a.xml", xml);
        junit
    }

    const INT: &str = "ruex-a::integration";

    #[test]
    fn nextest_junit_gives_each_test_its_outcome() {
        let junit = junit(NEXTEST);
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
    }

    #[test]
    fn test_missing_from_a_suite_that_is_there_is_suite_only() {
        assert_eq!(
            junit(NEXTEST).lookup(INT, "probe::deleted"),
            Lookup::SuiteOnly
        );
    }

    #[test]
    fn test_of_a_binary_no_file_holds_is_absent() {
        assert_eq!(
            junit(NEXTEST).lookup("other::binary", "probe::kept"),
            Lookup::Absent
        );
    }

    #[test]
    fn error_element_is_a_failure_and_a_flaky_pass_is_a_pass() {
        let xml = r#"<testsuites><testsuite name="s">
            <testcase name="e" classname="s"><error message="boom"/></testcase>
            <testcase name="f" classname="s"><flakyFailure message="once"/></testcase>
        </testsuite></testsuites>"#;
        let junit = junit(xml);
        assert_eq!(junit.lookup("s", "e"), Lookup::Ran(Outcome::Failed));
        assert_eq!(junit.lookup("s", "f"), Lookup::Ran(Outcome::Passed));
    }

    #[test]
    fn nested_suites_name_the_nearest_one() {
        let xml = r#"<testsuites><testsuite name="file"><testsuite name="outer">
            <testcase name="t"/></testsuite></testsuite></testsuites>"#;
        assert_eq!(
            junit(xml).lookup("outer", "t"),
            Lookup::Ran(Outcome::Passed)
        );
    }

    #[test]
    fn test_skipped_in_one_file_and_run_in_another_is_judged_by_the_run() {
        let skipped = r#"<testsuites><testsuite name="s"><testcase name="t"><skipped/></testcase></testsuite></testsuites>"#;
        let passed =
            r#"<testsuites><testsuite name="s"><testcase name="t"/></testsuite></testsuites>"#;
        let mut junit = Junit::default();
        junit.add("one.xml", skipped);
        assert_eq!(junit.lookup("s", "t"), Lookup::Skipped);
        junit.add("two.xml", passed);
        assert_eq!(junit.lookup("s", "t"), Lookup::Ran(Outcome::Passed));
    }

    #[test]
    fn malformed_file_is_listed_and_makes_every_missing_test_suite_only() {
        for xml in [
            "",
            "not xml at all",
            "<testsuites><testsuite name=\"s\"></testsuites>",
            "<html/>",
        ] {
            let junit = junit(xml);
            assert_eq!(junit.malformed, ["a.xml"], "{xml:?}");
            assert_eq!(junit.lookup("s", "t"), Lookup::SuiteOnly, "{xml:?}");
        }
    }

    #[test]
    fn malformed_file_adds_nothing_of_its_own() {
        let mut junit = Junit::default();
        junit.add(
            "bad.xml",
            r#"<testsuites><testsuite name="s"><testcase name="t"/></testsuite>"#,
        );
        assert_eq!(junit.lookup("s", "t"), Lookup::SuiteOnly);
    }

    #[test]
    fn case_outside_any_suite_is_named_by_its_classname() {
        let xml = r#"<testsuites><testcase name="t" classname="loose"/></testsuites>"#;
        assert_eq!(
            junit(xml).lookup("loose", "t"),
            Lookup::Ran(Outcome::Passed)
        );
    }

    #[test]
    fn failure_beats_skipped_and_neither_counts_outside_a_case() {
        let xml = r#"<testsuites><testsuite name="s"><failure/><skipped/>
            <testcase name="t"><failure/><skipped/></testcase></testsuite></testsuites>"#;
        assert_eq!(junit(xml).lookup("s", "t"), Lookup::Ran(Outcome::Failed));
    }

    #[test]
    fn empty_run_is_valid_junit() {
        let junit = junit(r#"<testsuites name="nextest-run" tests="0"></testsuites>"#);
        assert!(junit.malformed.is_empty());
        assert_eq!(junit.lookup("s", "t"), Lookup::Absent);
    }

    #[test]
    fn bun_test_nested_describes_and_subdirectory_paths_match() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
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
        let junit = junit(xml);
        assert_eq!(
            junit.lookup_path("web/tests/sample.test.ts", "top level"),
            Lookup::Ran(Outcome::Passed)
        );
        assert_eq!(
            junit.lookup_path("web/tests/sample.test.ts", "outer › in outer"),
            Lookup::Ran(Outcome::Passed)
        );
        assert_eq!(
            junit.lookup_path("web/tests/sample.test.ts", "outer › inner › deep failing"),
            Lookup::Ran(Outcome::Failed)
        );
        assert_eq!(
            junit.lookup_path("web/tests/sample.test.ts", "outer › inner › deep skipped"),
            Lookup::Skipped
        );
        assert_eq!(
            junit.lookup_path("web/tests/sample.test.ts", "deleted"),
            Lookup::SuiteOnly
        );
        assert_eq!(
            junit.lookup_path("web/tests/other.test.ts", "top level"),
            Lookup::Absent
        );
    }

    #[test]
    fn playwright_junit_with_testdir_and_project_prefix_matches() {
        let xml = r#"<testsuites>
  <testsuite name="login.spec.ts" hostname="chromium" tests="2" failures="1">
    <testcase name="Auth › signs in" classname="login.spec.ts" />
    <testcase name="[chromium] › Auth › rejects bad password" classname="login.spec.ts">
      <failure message="expected 401" />
    </testcase>
  </testsuite>
</testsuites>"#;
        let junit = junit(xml);
        assert_eq!(
            junit.lookup_path("e2e/login.spec.ts", "Auth › signs in"),
            Lookup::Ran(Outcome::Passed)
        );
        assert_eq!(
            junit.lookup_path("e2e/login.spec.ts", "Auth › rejects bad password"),
            Lookup::Ran(Outcome::Failed)
        );
        assert_eq!(
            junit.lookup_path("e2e/login.spec.ts", "Auth › missing"),
            Lookup::SuiteOnly
        );
    }
}
