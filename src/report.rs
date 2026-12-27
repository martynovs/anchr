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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluate::evaluate;
    use crate::junit::Junit;
    use crate::link::Link as Source;
    use crate::pages::Requirement as Page;

    fn entries() -> Vec<Entry> {
        let requirements: Vec<Page> = ["a", "a.x", "a.y", "b", "c"]
            .iter()
            .enumerate()
            .map(|(i, id)| Page {
                id: (*id).to_string(),
                file: "p.md".into(),
                line: i + 1,
            })
            .collect();
        let link = |id: &str, name: &str| Source::test(id, "t.rs", 7, "bin", name);
        let links = [link("a.x", "ok"), link("a.y", "bad"), link("b", "gone")];
        let mut junit = Junit::default();
        junit.add(
            "j.xml",
            r#"<testsuites><testsuite name="bin"><testcase name="ok"/><testcase name="bad"><failure/></testcase></testsuite></testsuites>"#,
        );
        evaluate(&requirements, &links, Some(&junit))
    }

    #[test]
    fn text_gives_the_counts_then_each_requirement_that_is_not_satisfied() {
        let expected = "satisfied 1\nfailed 1\nno-evidence 1\nnot-evaluated 0\nrecorded 0\nunlinked 1\n\
            failed a (p.md:1)\n\
            failed a.y (p.md:3)\n  failed bin bad (t.rs:7)\n\
            no-evidence b (p.md:4)\n  no-evidence bin gone (t.rs:7)\n\
            unlinked c (p.md:5)\n";
        assert_eq!(text(&entries()), expected);
    }

    #[test]
    fn json_holds_the_counts_and_every_requirement_with_its_links() {
        let value: serde_json::Value = serde_json::from_str(&json(&entries())).unwrap();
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
}
