//! A project on disk: the pages, the sources and the baseline a config names, read.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::baseline::Baseline;
use crate::check::{check, collect_pages};
use crate::config::{Adapter, Config, expand};
use crate::evaluate::{Entry, evaluate};
use crate::finding::Finding;
use crate::junit::Junit;
use crate::link::Link;
use crate::pages::Requirement;
use crate::recorded;
use crate::rust::links as rust_links;
use crate::typescript::links as ts_links;

/// Everything `anchr` reads of a project before it looks at a JUnit.
#[derive(Debug)]
pub struct Project {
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
                    Adapter::Rust => rust_links::scan(root, &file, &text, &source.test_attributes),
                    Adapter::TypeScript => ts_links::scan(&file, &text),
                    Adapter::Quint => recorded::scan_quint(&file, &text),
                    Adapter::Tla => recorded::scan_tla(&file, &text),
                    Adapter::TypeSpec => recorded::scan_typespec(&file, &text),
                    Adapter::Mjs => recorded::scan_mjs(&file, &text),
                    Adapter::Shell => recorded::scan_shell(&file, &text, &source.case_words),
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const CONFIG: &str = "pages = [\"docs/*.md\"]\nbaseline = \"base.txt\"\n\n[[source]]\nadapter = \"rust\"\nglobs = [\"tests/*.rs\"]\n";

    fn project(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, content) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, content).unwrap();
        }
        dir
    }

    fn load(dir: &TempDir) -> Result<Project, String> {
        let config = Config::parse(CONFIG)?;
        Project::load(&config, dir.path())
    }

    fn base_files() -> Vec<(&'static str, &'static str)> {
        vec![
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("docs/a.md", "r[a.one]\nText.\n\nr[a.two]\nText.\n"),
            ("tests/t.rs", "// r[verify a.one]\n#[test]\nfn one() {}\n"),
        ]
    }

    #[test]
    fn load_reads_pages_sources_and_a_missing_baseline_as_empty() {
        let dir = project(&base_files());
        let project = load(&dir).unwrap();
        assert_eq!(project.requirements.len(), 2);
        assert_eq!(project.links.len(), 1);
        assert!(project.baseline.ids.is_empty());
        assert_eq!(
            project
                .check()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["docs/a.md:4: requirement `a.two` has no link and is not in the baseline"]
        );
    }

    #[test]
    fn baseline_file_lets_an_unlinked_requirement_pass() {
        let mut files = base_files();
        files.push(("base.txt", "a.two\n"));
        assert!(load(&project(&files)).unwrap().check().is_empty());
    }

    #[test]
    fn source_matched_by_two_groups_is_read_once() {
        let dir = project(&base_files());
        let config = Config::parse(&format!(
            "{CONFIG}\n[[source]]\nadapter = \"rust\"\nglobs = [\"tests/t.rs\"]\n"
        ))
        .unwrap();
        let project = Project::load(&config, dir.path()).unwrap();
        assert_eq!(project.links.len(), 1);
    }

    #[test]
    fn glob_that_matches_nothing_is_an_error_not_an_empty_project() {
        let dir = project(&[("Cargo.toml", "[package]\nname = \"p\"\n")]);
        assert_eq!(load(&dir).unwrap_err(), "glob `docs/*.md` matches no file");
    }

    #[test]
    fn evaluate_uses_the_links_of_the_sources() {
        let dir = project(&base_files());
        let entries = load(&dir).unwrap().evaluate(None);
        assert_eq!(entries[0].links.len(), 1);
        assert_eq!(entries[1].links.len(), 0);
    }
}
