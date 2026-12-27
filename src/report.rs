//! `anchr report`: the counts of each state, then each requirement that is not satisfied, as text
//! or as JSON.

use std::fmt::Write;

use serde::Serialize;

use crate::evaluate::{Counts, Entry, State};

/// The report in the order of its lines: the six counts, then one line per requirement that is
/// not satisfied, a case's or a parent's included, each followed by its links that are not.
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
pub fn text(entries: &[Entry]) -> String {
    let counts = Counts::of(entries);
    let mut out = String::new();
    for (state, count) in [
        (State::Satisfied, counts.satisfied),
        (State::Failed, counts.failed),
        (State::NoEvidence, counts.no_evidence),
        (State::NotEvaluated, counts.not_evaluated),
        (State::Recorded, counts.recorded),
        (State::Unlinked, counts.unlinked),
    ] {
        let _ = writeln!(out, "{state} {count}");
    }
    for entry in entries.iter().filter(|e| e.state != State::Satisfied) {
        let requirement = &entry.requirement;
        let _ = writeln!(
            out,
            "{} {} ({}:{})",
            entry.state, requirement.id, requirement.file, requirement.line
        );
        if !entry.carried_by.is_empty() {
            let _ = writeln!(out, "  carried-by {}", entry.carried_by.join(", "));
        }
        for (link, state) in entry.links.iter().filter(|(_, s)| *s != State::Satisfied) {
            let _ = writeln!(
                out,
                "  {state} {} {} ({}:{})",
                link.binary, link.name, link.file, link.line
            );
        }
    }
    out
}

#[derive(Serialize)]
struct Report<'a> {
    counts: Counts,
    requirements: Vec<Requirement<'a>>,
}

#[derive(Serialize)]
struct Requirement<'a> {
    id: &'a str,
    state: State,
    file: &'a str,
    line: usize,
    cases: &'a [String],
    #[serde(rename = "carried-by", skip_serializing_if = "Vec::is_empty")]
    carried_by: &'a Vec<String>,
    links: Vec<Link<'a>>,
}

#[derive(Serialize)]
struct Link<'a> {
    state: State,
    file: &'a str,
    line: usize,
    test: Test<'a>,
}

#[derive(Serialize)]
struct Test<'a> {
    binary: &'a str,
    name: &'a str,
}

/// The report as JSON: `counts`, and every requirement in id order with its links.
///
/// # Panics
///
/// Never panics in practice; `Report` is always serialisable to JSON.
pub fn json(entries: &[Entry]) -> String {
    let report = Report {
        counts: Counts::of(entries),
        requirements: entries
            .iter()
            .map(|e| Requirement {
                id: &e.requirement.id,
                state: e.state,
                file: &e.requirement.file,
                line: e.requirement.line,
                cases: &e.cases,
                carried_by: &e.carried_by,
                links: e
                    .links
                    .iter()
                    .map(|(l, state)| Link {
                        state: *state,
                        file: &l.file,
                        line: l.line,
                        test: Test {
                            binary: &l.binary,
                            name: &l.name,
                        },
                    })
                    .collect(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&report).expect("a report is serialisable")
}
