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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_one_id_per_line_and_skips_blank_lines() {
        let (baseline, findings) = Baseline::parse("b.txt", "a.b\n\n  c.d  \n");
        assert_eq!(
            baseline.ids,
            [("a.b".to_string(), 1), ("c.d".to_string(), 3)]
        );
        assert!(findings.is_empty());
        assert!(baseline.contains("c.d") && !baseline.contains("a"));
    }

    #[test]
    fn parse_reports_a_line_that_is_no_id() {
        let (baseline, findings) = Baseline::parse("b.txt", "a.b\nNot An Id\n");
        assert_eq!(baseline.ids.len(), 1);
        assert_eq!(
            findings[0].to_string(),
            "b.txt:2: baseline line `Not An Id` is no requirement id"
        );
    }

    #[test]
    fn render_sorts_and_ends_each_line() {
        let ids = ["b.c", "a", "b.c"].map(String::from);
        assert_eq!(render(&ids), "a\nb.c\n");
        assert_eq!(render(&[]), "");
    }
}
