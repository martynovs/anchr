//! The baseline: the requirements allowed to have no link yet. It may only shrink.

use crate::finding::Finding;
use crate::id;

/// The ids of a baseline file with the line each is on.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Baseline {
    pub file: String,
    pub ids: Vec<(String, usize)>,
}

impl Baseline {
    /// Reads a baseline: one id per line, blank lines ignored. A line that is no id is a finding.
    pub fn parse(file: &str, text: &str) -> (Self, Vec<Finding>) {
        let mut baseline = Baseline {
            file: file.to_string(),
            ids: Vec::new(),
        };
        let mut findings = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let id = line.trim();
            if id.is_empty() {
                continue;
            }
            if id::is_valid(id) {
                baseline.ids.push((id.to_string(), index + 1));
            } else {
                findings.push(Finding::new(
                    file,
                    index + 1,
                    format!("baseline line `{id}` is no requirement id"),
                ));
            }
        }
        (baseline, findings)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|(known, _)| known == id)
    }
}

/// The text of a baseline holding `ids`: sorted, one per line.
pub fn render(ids: &[String]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut out = String::new();
    for id in &sorted {
        out.push_str(id);
        out.push('\n');
    }
    out
}
