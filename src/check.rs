//! `anchr check`: what is wrong with the requirements, the links and the baseline, read from the
//! pages and the sources alone.

use std::collections::{BTreeMap, HashSet};

use crate::baseline::Baseline;
use crate::finding::Finding;
use crate::id;
use crate::pages::{self, Requirement};
use crate::rust::links::Link;

/// The requirements of every page, with findings for malformed markers and for an id that a
/// second page defines again. `pages` are (file, text); the first definition of an id wins.
pub fn collect_pages(pages: &[(String, String)]) -> (Vec<Requirement>, Vec<Finding>) {
    let mut requirements: Vec<Requirement> = Vec::new();
    let mut findings = Vec::new();
    for (file, text) in pages {
        let (found, problems) = pages::scan(file, text);
        findings.extend(problems);
        for requirement in found {
            if let Some(first) = requirements.iter().find(|r| r.id == requirement.id) {
                let message = format!(
                    "requirement `{}` is already defined at {}:{}",
                    requirement.id, first.file, first.line
                );
                findings.push(Finding::new(&requirement.file, requirement.line, message));
            } else {
                requirements.push(requirement);
            }
        }
    }
    (requirements, findings)
}

/// The findings of the requirements, the links and the baseline together, sorted.
pub fn check(requirements: &[Requirement], links: &[Link], baseline: &Baseline) -> Vec<Finding> {
    let defined: BTreeMap<&str, &Requirement> =
        requirements.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut cases: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for id in defined.keys() {
        if let Some(parent) = id::parent(id).filter(|p| defined.contains_key(p)) {
            cases.entry(parent).or_default().push(id);
        }
    }
    let linked: HashSet<&str> = links.iter().map(|l| l.id.as_str()).collect();
    let mut findings = Vec::new();
    for link in links {
        let id = link.id.as_str();
        let message = if !defined.contains_key(id) {
            format!("`r[verify {id}]` names no requirement")
        } else if let Some(kids) = cases.get(id) {
            format!(
                "`r[verify {id}]` names a requirement with cases: link {}",
                kids.join(", ")
            )
        } else {
            continue;
        };
        findings.push(Finding::new(&link.file, link.line, message));
    }
    for (id, line) in &baseline.ids {
        let id = id.as_str();
        let message = if !defined.contains_key(id) {
            format!("baseline line `{id}` names no requirement")
        } else if let Some(kids) = cases.get(id) {
            format!(
                "baseline line `{id}` names a requirement with cases: baseline {}",
                kids.join(", ")
            )
        } else if linked.contains(id) {
            format!("baseline line `{id}` is linked now: remove it")
        } else {
            continue;
        };
        findings.push(Finding::new(&baseline.file, *line, message));
    }
    for requirement in requirements {
        let id = requirement.id.as_str();
        if !cases.contains_key(id) && !linked.contains(id) && !baseline.contains(id) {
            let message = format!("requirement `{id}` has no link and is not in the baseline");
            findings.push(Finding::new(&requirement.file, requirement.line, message));
        }
    }
    findings.sort();
    findings.dedup();
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str) -> Requirement {
        Requirement {
            id: id.to_string(),
            file: "p.md".into(),
            line: 4,
        }
    }

    fn link(id: &str) -> Link {
        Link {
            id: id.to_string(),
            file: "t.rs".into(),
            line: 9,
            binary: "b".into(),
            name: "n".into(),
        }
    }

    fn baseline(ids: &[&str]) -> Baseline {
        Baseline {
            file: "base.txt".into(),
            ids: ids
                .iter()
                .enumerate()
                .map(|(i, id)| (id.to_string(), i + 1))
                .collect(),
        }
    }

    fn found(requirements: &[Requirement], links: &[Link], baseline: &Baseline) -> Vec<String> {
        check(requirements, links, baseline)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn pages(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect()
    }

    #[test]
    fn duplicate_id_across_two_pages_is_a_finding_naming_the_first() {
        let (requirements, findings) = collect_pages(&pages(&[
            ("a.md", "r[x.y]\nOne.\n"),
            ("b.md", "intro\n\nr[x.y]\nTwo.\n"),
        ]));
        assert_eq!(requirements.len(), 1);
        assert_eq!(requirements[0].file, "a.md");
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].to_string(),
            "b.md:3: requirement `x.y` is already defined at a.md:1"
        );
    }

    #[test]
    fn duplicate_id_in_one_page_is_a_finding() {
        let (_, findings) = collect_pages(&pages(&[("a.md", "r[x]\nOne.\n\nr[x]\nTwo.\n")]));
        assert_eq!(
            findings[0].to_string(),
            "a.md:4: requirement `x` is already defined at a.md:1"
        );
    }

    #[test]
    fn page_findings_are_carried_along() {
        let (requirements, findings) = collect_pages(&pages(&[("a.md", "r[Bad]\nText.\n")]));
        assert!(requirements.is_empty());
        assert_eq!(findings.len(), 1);
    }

    #[test]
    fn new_unlinked_requirement_the_baseline_lacks_is_a_finding() {
        let got = found(&[req("a")], &[], &baseline(&[]));
        assert_eq!(
            got,
            ["p.md:4: requirement `a` has no link and is not in the baseline"]
        );
    }

    #[test]
    fn unlinked_requirement_in_the_baseline_passes() {
        assert!(found(&[req("a")], &[], &baseline(&["a"])).is_empty());
    }

    #[test]
    fn linked_requirement_passes_and_one_still_in_the_baseline_fails() {
        assert!(found(&[req("a")], &[link("a")], &baseline(&[])).is_empty());
        assert_eq!(
            found(&[req("a")], &[link("a")], &baseline(&["a"])),
            ["base.txt:1: baseline line `a` is linked now: remove it"]
        );
    }

    #[test]
    fn baseline_line_naming_no_requirement_is_a_finding() {
        assert_eq!(
            found(&[req("a")], &[], &baseline(&["a", "gone"])),
            ["base.txt:2: baseline line `gone` names no requirement"]
        );
    }

    #[test]
    fn link_to_an_id_no_page_defines_is_a_finding() {
        assert_eq!(
            found(&[req("a")], &[link("a"), link("nope")], &baseline(&[])),
            ["t.rs:9: `r[verify nope]` names no requirement"]
        );
    }

    #[test]
    fn link_to_a_requirement_with_cases_is_a_finding_and_so_is_its_baseline_line() {
        let requirements = [req("a"), req("a.x"), req("a.y")];
        let got = found(
            &requirements,
            &[link("a"), link("a.x"), link("a.y")],
            &baseline(&[]),
        );
        assert_eq!(
            got,
            ["t.rs:9: `r[verify a]` names a requirement with cases: link a.x, a.y"]
        );
        let got = found(
            &requirements,
            &[link("a.x"), link("a.y")],
            &baseline(&["a"]),
        );
        assert_eq!(
            got,
            ["base.txt:1: baseline line `a` names a requirement with cases: baseline a.x, a.y"]
        );
    }

    #[test]
    fn unlinked_cases_are_the_baseline_s_business_not_their_parent() {
        let requirements = [req("a"), req("a.x"), req("a.y")];
        assert!(found(&requirements, &[link("a.x")], &baseline(&["a.y"])).is_empty());
        let got = found(&requirements, &[link("a.x")], &baseline(&[]));
        assert_eq!(
            got,
            ["p.md:4: requirement `a.y` has no link and is not in the baseline"]
        );
    }

    #[test]
    fn findings_come_sorted() {
        let got = found(&[req("b"), req("a")], &[], &baseline(&[]));
        assert_eq!(got.len(), 2);
        assert!(got[0] <= got[1]);
    }
}
