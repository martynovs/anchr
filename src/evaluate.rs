//! The state of each requirement: from its links and the JUnit given to the run.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::junit::{Junit, Lookup, Outcome};
use crate::link::Link;
use crate::pages::Requirement;

/// What the run knows of a requirement. Declared worst first: a requirement or a parent takes the
/// smallest state of its links or its cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Failed,
    NoEvidence,
    Unlinked,
    NotEvaluated,
    Recorded,
    Satisfied,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            State::Failed => "failed",
            State::NoEvidence => "no-evidence",
            State::Unlinked => "unlinked",
            State::NotEvaluated => "not-evaluated",
            State::Recorded => "recorded",
            State::Satisfied => "satisfied",
        })
    }
}

/// A requirement with its state, its links each with theirs, and its cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub requirement: Requirement,
    pub state: State,
    pub links: Vec<(Link, State)>,
    /// The ids of the requirements that are cases of this one.
    pub cases: Vec<String>,
}

/// The state of one link. A recorded proof is always `recorded`; without a JUnit, a runnable test
/// link is `not-evaluated`.
pub fn link_state(link: &Link, junit: Option<&Junit>) -> State {
    if link.recorded {
        return State::Recorded;
    }
    let Some(junit) = junit else {
        return State::NotEvaluated;
    };
    let found = if link.path_suite {
        junit.lookup_path(&link.binary, &link.name)
    } else {
        junit.lookup(&link.binary, &link.name)
    };
    match found {
        Lookup::Ran(Outcome::Passed) => State::Satisfied,
        Lookup::Ran(_) => State::Failed,
        Lookup::Skipped | Lookup::Absent => State::NotEvaluated,
        Lookup::SuiteOnly => State::NoEvidence,
    }
}

/// Evaluates every requirement, sorted by id.
pub fn evaluate(requirements: &[Requirement], links: &[Link], junit: Option<&Junit>) -> Vec<Entry> {
    let mut entries: BTreeMap<&str, Entry> = requirements
        .iter()
        .map(|r| {
            let entry = Entry {
                requirement: r.clone(),
                state: State::Unlinked,
                links: Vec::new(),
                cases: Vec::new(),
            };
            (r.id.as_str(), entry)
        })
        .collect();
    for link in links {
        if let Some(entry) = entries.get_mut(link.id.as_str()) {
            entry.links.push((link.clone(), link_state(link, junit)));
        }
    }
    let ids: Vec<String> = entries.keys().map(ToString::to_string).collect();
    for id in &ids {
        if let Some(parent) = crate::id::parent(id).filter(|p| entries.contains_key(p))
            && let Some(entry) = entries.get_mut(parent)
        {
            entry.cases.push(id.clone());
        }
    }
    let mut by_depth = ids;
    by_depth.sort_by_key(|id| std::cmp::Reverse(id.matches('.').count()));
    for id in by_depth {
        let Some(entry) = entries.get(id.as_str()) else {
            continue;
        };
        let own = entry.links.iter().map(|(_, s)| *s);
        let cases = entry
            .cases
            .iter()
            .filter_map(|c| entries.get(c.as_str()).map(|e| e.state));
        let state = own.chain(cases).min().unwrap_or(State::Unlinked);
        if let Some(slot) = entries.get_mut(id.as_str()) {
            slot.state = state;
        }
    }
    entries.into_values().collect()
}

/// The count of each state over the requirements that have no cases, in the order `satisfied`,
/// `failed`, `no-evidence`, `not-evaluated`, `recorded`, `unlinked`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub satisfied: usize,
    pub failed: usize,
    #[serde(rename = "no-evidence")]
    pub no_evidence: usize,
    #[serde(rename = "not-evaluated")]
    pub not_evaluated: usize,
    pub recorded: usize,
    pub unlinked: usize,
}

impl Counts {
    pub fn of(entries: &[Entry]) -> Self {
        let mut counts = Counts::default();
        for entry in entries.iter().filter(|e| e.cases.is_empty()) {
            match entry.state {
                State::Satisfied => counts.satisfied += 1,
                State::Failed => counts.failed += 1,
                State::NoEvidence => counts.no_evidence += 1,
                State::NotEvaluated => counts.not_evaluated += 1,
                State::Recorded => counts.recorded += 1,
                State::Unlinked => counts.unlinked += 1,
            }
        }
        counts
    }
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "satisfied {}, failed {}, no-evidence {}, not-evaluated {}, recorded {}, unlinked {}",
            self.satisfied,
            self.failed,
            self.no_evidence,
            self.not_evaluated,
            self.recorded,
            self.unlinked
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str) -> Requirement {
        Requirement {
            id: id.to_string(),
            file: "p.md".into(),
            line: 1,
        }
    }

    fn link(id: &str, binary: &str, name: &str) -> Link {
        Link::test(id, "t.rs", 1, binary, name)
    }

    const XML: &str = r#"<testsuites><testsuite name="b">
        <testcase name="passes" classname="b"/>
        <testcase name="fails" classname="b"><failure message="x"/></testcase>
        <testcase name="skips" classname="b"><skipped/></testcase>
    </testsuite></testsuites>"#;

    fn junit() -> Junit {
        let mut junit = Junit::default();
        junit.add("a.xml", XML);
        junit
    }

    fn states(
        requirements: &[Requirement],
        links: &[Link],
        junit: Option<&Junit>,
    ) -> Vec<(String, State)> {
        evaluate(requirements, links, junit)
            .into_iter()
            .map(|e| (e.requirement.id, e.state))
            .collect()
    }

    fn one(links: &[Link], junit: Option<&Junit>) -> State {
        states(&[req("a")], links, junit)[0].1
    }

    #[test]
    fn requirement_with_no_link_is_unlinked_whatever_the_junit_holds() {
        assert_eq!(one(&[], None), State::Unlinked);
        assert_eq!(one(&[], Some(&junit())), State::Unlinked);
    }

    #[test]
    fn linked_test_that_passed_satisfies() {
        assert_eq!(
            one(&[link("a", "b", "passes")], Some(&junit())),
            State::Satisfied
        );
    }

    #[test]
    fn linked_test_that_failed_is_failed() {
        assert_eq!(
            one(&[link("a", "b", "fails")], Some(&junit())),
            State::Failed
        );
    }

    #[test]
    fn linked_test_missing_from_a_suite_in_the_run_is_no_evidence() {
        assert_eq!(
            one(&[link("a", "b", "deleted")], Some(&junit())),
            State::NoEvidence
        );
    }

    #[test]
    fn linked_test_of_a_binary_no_file_holds_is_not_evaluated() {
        assert_eq!(
            one(&[link("a", "other", "passes")], Some(&junit())),
            State::NotEvaluated
        );
    }

    #[test]
    fn linked_test_that_was_skipped_is_not_evaluated() {
        assert_eq!(
            one(&[link("a", "b", "skips")], Some(&junit())),
            State::NotEvaluated
        );
    }

    #[test]
    fn link_is_not_evaluated_when_no_junit_was_given() {
        assert_eq!(one(&[link("a", "b", "passes")], None), State::NotEvaluated);
    }

    #[test]
    fn requirement_takes_the_worst_state_of_its_links() {
        let links = [
            link("a", "b", "passes"),
            link("a", "b", "deleted"),
            link("a", "b", "fails"),
        ];
        assert_eq!(one(&links, Some(&junit())), State::Failed);
        assert_eq!(one(&links[..2], Some(&junit())), State::NoEvidence);
        assert_eq!(
            one(
                &[link("a", "b", "passes"), link("a", "b", "skips")],
                Some(&junit())
            ),
            State::NotEvaluated
        );
    }

    #[test]
    fn evidence_of_one_id_never_satisfies_another() {
        let got = states(
            &[req("a"), req("b")],
            &[link("b", "b", "passes")],
            Some(&junit()),
        );
        assert_eq!(
            got,
            [
                ("a".to_string(), State::Unlinked),
                ("b".to_string(), State::Satisfied)
            ]
        );
    }

    #[test]
    fn parent_takes_the_worst_state_of_its_cases() {
        let requirements = [req("a"), req("a.x"), req("a.y")];
        let both = [link("a.x", "b", "passes"), link("a.y", "b", "passes")];
        assert_eq!(
            states(&requirements, &both, Some(&junit()))[0].1,
            State::Satisfied
        );
        let one_failing = [link("a.x", "b", "passes"), link("a.y", "b", "fails")];
        assert_eq!(
            states(&requirements, &one_failing, Some(&junit()))[0].1,
            State::Failed
        );
        let one_unlinked = [link("a.x", "b", "passes")];
        assert_eq!(
            states(&requirements, &one_unlinked, Some(&junit()))[0].1,
            State::Unlinked
        );
    }

    #[test]
    fn grandparent_sees_through_the_parent() {
        let requirements = [req("a"), req("a.b"), req("a.b.c")];
        let got = states(
            &requirements,
            &[link("a.b.c", "b", "fails")],
            Some(&junit()),
        );
        assert_eq!(
            got.iter().map(|(_, s)| *s).collect::<Vec<_>>(),
            [State::Failed; 3]
        );
    }

    #[test]
    fn sibling_prefix_is_not_a_parent() {
        let requirements = [req("a.b"), req("a.bc")];
        let entries = evaluate(&requirements, &[], None);
        assert!(entries.iter().all(|e| e.cases.is_empty()));
    }

    #[test]
    fn counts_cover_the_requirements_with_no_cases() {
        let requirements = [req("a"), req("a.x"), req("a.y"), req("c")];
        let links = [link("a.x", "b", "passes"), link("a.y", "b", "fails")];
        let entries = evaluate(&requirements, &links, Some(&junit()));
        let counts = Counts::of(&entries);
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
    }

    #[test]
    fn recorded_link_is_recorded_with_or_without_junit() {
        let rec = Link::recorded("a", "specs/a.qnt", 3, "quint", "val ok");
        assert_eq!(one(std::slice::from_ref(&rec), None), State::Recorded);
        assert_eq!(
            one(std::slice::from_ref(&rec), Some(&junit())),
            State::Recorded
        );
        assert_eq!(
            one(&[rec, link("a", "b", "passes")], Some(&junit())),
            State::Recorded
        );
    }

    #[test]
    fn state_names_are_the_closed_set() {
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
}
