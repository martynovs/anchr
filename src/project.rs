//! A project on disk: the pages, the sources and the baseline a config names, read.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters;
use crate::adapters::likec4::Carry;
use crate::baseline::Baseline;
use crate::check::{check, check_carries, collect_pages};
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
    /// The baseline's path, if configured.
    pub baseline_path: Option<PathBuf>,
    /// Architecture elements and the requirements they carry (from `.c4` files).
    pub carries: Vec<Carry>,
    /// What reading the pages, the sources and the baseline found wrong.
    pub findings: Vec<Finding>,
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

type ScanResult = (Vec<Link>, Vec<Carry>, Vec<Finding>);

fn scan_file(
    root: &Path,
    file: &str,
    explicit: Option<Adapter>,
    test_attributes: &[String],
    case_words: &[String],
) -> Result<ScanResult, String> {
    let adapter = explicit
        .or_else(|| Adapter::from_path(file))
        .ok_or_else(|| format!("cannot infer adapter for `{file}`: unknown extension"))?;
    if adapter == Adapter::Shell && case_words.is_empty() {
        return Err(format!("`shell` source `{file}` requires `case-words`"));
    }
    let text = read(&root.join(file))?;
    let default_attrs;
    let attrs = if test_attributes.is_empty() {
        default_attrs = adapter.default_attributes();
        default_attrs.as_slice()
    } else {
        test_attributes
    };
    if adapter == Adapter::LikeC4 {
        let (carries, findings) = adapters::likec4::scan(file, &text);
        return Ok((Vec::new(), carries, findings));
    }
    let (links, findings) = match adapter {
        Adapter::Rust => adapters::rust::scan(root, file, &text, attrs),
        Adapter::CSharp => adapters::csharp::scan(file, &text, attrs),
        Adapter::TypeScript => adapters::typescript::scan(file, &text),
        Adapter::Quint => adapters::quint::scan(file, &text),
        Adapter::Tla => adapters::tla::scan(file, &text),
        Adapter::TypeSpec => adapters::typespec::scan(file, &text),
        Adapter::Shell => adapters::shell::scan(file, &text, case_words),
        Adapter::LikeC4 => (Vec::new(), Vec::new()),
    };
    Ok((links, Vec::new(), findings))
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
        let mut carries = Vec::new();
        let mut seen = HashSet::new();
        for source in &config.sources {
            for file in expand(root, &source.globs)? {
                if !seen.insert(file.clone()) {
                    continue;
                }
                let (mut found, found_carries, problems) = scan_file(
                    root,
                    &file,
                    source.adapter,
                    &source.test_attributes,
                    &source.case_words,
                )?;
                if !source.junit.is_empty() {
                    for link in &mut found {
                        if !link.recorded {
                            link.report_globs.clone_from(&source.junit);
                        }
                    }
                }
                links.extend(found);
                carries.extend(found_carries);
                findings.extend(problems);
            }
        }
        for file in expand(root, &config.globs)? {
            if !seen.insert(file.clone()) {
                continue;
            }
            let (found, found_carries, problems) = scan_file(root, &file, None, &[], &[])?;
            links.extend(found);
            carries.extend(found_carries);
            findings.extend(problems);
        }
        let (baseline, baseline_path) = if let Some(rel) = &config.baseline {
            let path = root.join(rel);
            let (base, problems) = match fs::read_to_string(&path) {
                Ok(text) => Baseline::parse(rel, &text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
                    Baseline {
                        file: rel.clone(),
                        ids: Vec::new(),
                    },
                    Vec::new(),
                ),
                Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
            };
            findings.extend(problems);
            (base, Some(path))
        } else {
            (
                Baseline {
                    file: String::new(),
                    ids: Vec::new(),
                },
                None,
            )
        };
        Ok(Self {
            pages,
            requirements,
            links,
            baseline,
            baseline_path,
            carries,
            findings,
        })
    }

    /// The findings of `anchr check`, sorted.
    pub fn check(&self) -> Vec<Finding> {
        let mut findings = self.findings.clone();
        findings.extend(check(&self.requirements, &self.links, &self.baseline));
        findings.extend(check_carries(&self.requirements, &self.carries));
        findings.sort();
        findings.dedup();
        findings
    }

    pub fn evaluate(&self, junit: Option<&Junit>) -> Vec<Entry> {
        let mut entries = evaluate(&self.requirements, &self.links, junit);
        if !self.carries.is_empty() {
            for entry in &mut entries {
                let mut carriers: Vec<String> = self
                    .carries
                    .iter()
                    .filter(|c| c.id == entry.requirement.id)
                    .map(|c| c.element.clone())
                    .collect();
                carriers.sort();
                carriers.dedup();
                entry.carried_by = carriers;
            }
        }
        entries
    }
}
