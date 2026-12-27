//! `anchr check`: what is wrong with the requirements, the links and the baseline, read from the
//! pages and the sources alone.

use std::collections::{BTreeMap, HashSet};

use crate::baseline::Baseline;
use crate::carried::CarriedBy;
use crate::finding::Finding;
use crate::id;
use crate::link::Link;
use crate::pages::{self, Requirement};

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

/// Validates that every requirement id listed in `carried_by` is defined in `requirements`.
pub fn check_carried_by(requirements: &[Requirement], carried_by: &CarriedBy) -> Vec<Finding> {
    let defined: HashSet<&str> = requirements.iter().map(|r| r.id.as_str()).collect();
    let mut findings = Vec::new();
    for (element, ids) in &carried_by.elements {
        for id in ids {
            if !defined.contains(id.as_str()) {
                findings.push(Finding::new(
                    &carried_by.file,
                    0,
                    format!("carried-by element `{element}` names no requirement `{id}`"),
                ));
            }
        }
    }
    findings
}
