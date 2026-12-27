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

/// A requirement with its state, its links each with theirs, its cases, and any architecture
/// elements carrying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub requirement: Requirement,
    pub state: State,
    pub links: Vec<(Link, State)>,
    /// The ids of the requirements that are cases of this one.
    pub cases: Vec<String>,
    /// Architecture elements that carry this requirement (from `carried-by`).
    pub carried_by: Vec<String>,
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
        Lookup::Absent
            if !link.report_globs.is_empty() && junit.has_non_empty_report(&link.report_globs) =>
        {
            State::NoEvidence
        }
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
                carried_by: Vec::new(),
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
        let state = combine_states(own.chain(cases));
        if let Some(slot) = entries.get_mut(id.as_str()) {
            slot.state = state;
        }
    }
    entries.into_values().collect()
}

/// Combines link or case states: worst state wins, except `satisfied` + `recorded` (with no worse
/// state) yields `satisfied` so a passing test is not hidden by a co-existing recorded proof.
fn combine_states(states: impl Iterator<Item = State>) -> State {
    let mut worst: Option<State> = None;
    let mut has_satisfied = false;
    for state in states {
        if state == State::Satisfied {
            has_satisfied = true;
        }
        worst = Some(match worst {
            Some(current) => current.min(state),
            None => state,
        });
    }
    match worst {
        Some(State::Recorded) if has_satisfied => State::Satisfied,
        Some(state) => state,
        None => State::Unlinked,
    }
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
