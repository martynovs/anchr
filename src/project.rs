//! A project on disk: the pages, the sources and the baseline a config names, read.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters;
use crate::baseline::Baseline;
use crate::check::{check, collect_pages};
use crate::config::{Adapter, Config, expand};
use crate::evaluate::{Entry, evaluate};
use crate::finding::Finding;
use crate::junit::Junit;
use crate::link::Link;
use crate::pages::Requirement;

/// Everything `anchr` reads of a project before it looks at a JUnit.
#[derive(Debug)]
pub struct Project {
    pub pages: Vec<(String, String)>,
    pub requirements: Vec<Requirement>,
    pub links: Vec<Link>,
    pub baseline: Baseline,
    /// The baseline's path.
    pub baseline_path: PathBuf,
    /// What reading the pages, the sources and the baseline found wrong.
    pub findings: Vec<Finding>,
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

impl Project {
    /// Reads the pages, the sources and the baseline `config` names, under `root`.
    pub fn load(config: &Config, root: &Path) -> Result<Self, String> {
        let mut pages = Vec::new();
        for file in expand(root, &config.pages)? {
            pages.push((file.clone(), read(&root.join(&file))?));
        }
        let (requirements, mut findings) = collect_pages(&pages);
        let mut links = Vec::new();
        let mut seen = HashSet::new();
        for source in &config.sources {
            for file in expand(root, &source.globs)? {
                if !seen.insert(file.clone()) {
                    continue;
                }
                let text = read(&root.join(&file))?;
                let (found, problems) = match source.adapter {
                    Adapter::Rust => {
                        adapters::rust::scan(root, &file, &text, &source.test_attributes)
                    }
                    Adapter::TypeScript => adapters::typescript::scan(&file, &text),
                    Adapter::Quint => adapters::quint::scan(&file, &text),
                    Adapter::Tla => adapters::tla::scan(&file, &text),
                    Adapter::TypeSpec => adapters::typespec::scan(&file, &text),
                    Adapter::Mjs => adapters::mjs::scan(&file, &text),
                    Adapter::Shell => adapters::shell::scan(&file, &text, &source.case_words),
                };
                links.extend(found);
                findings.extend(problems);
            }
        }
        let baseline_path = root.join(&config.baseline);
        let (baseline, problems) = match fs::read_to_string(&baseline_path) {
            Ok(text) => Baseline::parse(&config.baseline, &text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
                Baseline {
                    file: config.baseline.clone(),
                    ids: Vec::new(),
                },
                Vec::new(),
            ),
            Err(e) => return Err(format!("cannot read {}: {e}", baseline_path.display())),
        };
        findings.extend(problems);
        Ok(Self {
            pages,
            requirements,
            links,
            baseline,
            baseline_path,
            findings,
        })
    }

    /// The findings of `anchr check`, sorted.
    pub fn check(&self) -> Vec<Finding> {
        let mut findings = self.findings.clone();
        findings.extend(check(&self.requirements, &self.links, &self.baseline));
        findings.sort();
        findings.dedup();
        findings
    }

    pub fn evaluate(&self, junit: Option<&Junit>) -> Vec<Entry> {
        evaluate(&self.requirements, &self.links, junit)
    }
}
