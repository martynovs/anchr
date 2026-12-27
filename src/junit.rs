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
    /// Each loaded JUnit file's normalized path and whether it contained at least one `<testcase>`.
    reports: Vec<(String, bool)>,
    /// The files that could not be read as JUnit.
    pub malformed: Vec<String>,
}

impl Junit {
    /// Adds the file `name` with the text `xml`. A file that is not JUnit adds nothing and is
    /// listed in `malformed`.
    pub fn add(&mut self, name: &str, xml: &str) {
        match parse(xml) {
            Ok(file) => {
                let has_cases = !file.cases.is_empty();
                self.reports.push((name.replace('\\', "/"), has_cases));
                self.suites.extend(file.suites);
                for (key, outcome) in file.cases {
                    self.cases.entry(key).or_default().push(outcome);
                }
            }
            Err(_) => self.malformed.push(name.to_string()),
        }
    }

    /// Whether any non-empty JUnit report loaded in this run matches one of `globs` (either
    /// against its full path or any `/` suffix, so config-relative globs match external CI paths).
    pub fn has_non_empty_report(&self, globs: &[String]) -> bool {
        self.reports.iter().any(|(path, has_cases)| {
            *has_cases
                && globs.iter().any(|g| {
                    glob::Pattern::new(g).is_ok_and(|pat| {
                        path_suffixes(path)
                            .into_iter()
                            .any(|cand| pat.matches(cand))
                    })
                })
        })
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
    /// The open `testcase`: `(nearest_suite, classname, name, outcome)`.
    case: Option<(String, String, String, Outcome)>,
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
                let classname = attribute(element, "classname")
                    .unwrap_or_default()
                    .replace('\\', "/");
                let suite = self
                    .suites
                    .last()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| classname.clone());
                let name = attribute(element, "name").unwrap_or_default();
                self.case = Some((suite, classname, name, Outcome::Passed));
            }
            "failure" | "error" => {
                if let Some((_, _, _, outcome)) = &mut self.case {
                    *outcome = Outcome::Failed;
                }
            }
            "skipped" => {
                if let Some((_, _, _, outcome @ Outcome::Passed)) = &mut self.case {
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
                if let Some((suite, classname, case_name, outcome)) = self.case.take() {
                    self.record_case(&suite, &case_name, outcome);
                    if !classname.is_empty() && classname != suite {
                        self.file.suites.insert(classname.clone());
                        self.record_case(&classname, &case_name, outcome);
                    }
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
    fn record_case(&mut self, suite: &str, case_name: &str, outcome: Outcome) {
        self.file
            .cases
            .push(((suite.to_string(), case_name.to_string()), outcome));
        if let Some(base) = strip_param_args(case_name) {
            self.file
                .cases
                .push(((suite.to_string(), base.to_string()), outcome));
        }
    }
}

/// Strips trailing parameterized arguments such as `TheoryCase(n: 1)` or `ParamCase(1)` emitted by
/// xUnit/NUnit while leaving titles with spaces like `outer (v1)` untouched.
fn strip_param_args(name: &str) -> Option<&str> {
    let rest = name.strip_suffix(')')?;
    let (base, _) = rest.split_once('(')?;
    (!base.is_empty() && !base.chars().any(char::is_whitespace)).then_some(base)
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
