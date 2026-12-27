//! `carried-by.json`: LikeC4 architecture export mapping each architecture element to the
//! requirement ids it carries.

use std::collections::BTreeMap;

use crate::finding::Finding;
use crate::id;

/// Architecture elements and the requirement ids each element carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarriedBy {
    pub file: String,
    pub elements: BTreeMap<String, Vec<String>>,
}

impl CarriedBy {
    /// Parses a JSON object mapping architecture element names to arrays of requirement ids.
    pub fn parse(file: &str, text: &str) -> Result<(Self, Vec<Finding>), String> {
        let raw: BTreeMap<String, Vec<String>> = serde_json::from_str(text)
            .map_err(|e| format!("{file}: invalid carried-by JSON: {e}"))?;
        let mut elements: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut findings = Vec::new();
        for (element, ids) in raw {
            let mut valid = Vec::new();
            for req_id in ids {
                if id::is_valid(&req_id) {
                    valid.push(req_id);
                } else {
                    findings.push(Finding::new(
                        file,
                        0,
                        format!(
                            "carried-by element `{element}` has malformed requirement id `{req_id}`"
                        ),
                    ));
                }
            }
            valid.sort();
            valid.dedup();
            elements.insert(element, valid);
        }
        Ok((
            Self {
                file: file.to_string(),
                elements,
            },
            findings,
        ))
    }

    /// Returns the sorted architecture element names that carry `req_id`.
    pub fn carriers_of(&self, req_id: &str) -> Vec<String> {
        self.elements
            .iter()
            .filter(|(_, ids)| ids.iter().any(|id| id == req_id))
            .map(|(element, _)| element.clone())
            .collect()
    }
}
