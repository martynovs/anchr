//! `anchr.toml`: where the pages, the sources, the JUnit files and the baseline are.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The language adapter that reads a source group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Adapter {
    Rust,
    TypeScript,
    Quint,
    #[serde(alias = "tla+", alias = "tlaplus")]
    Tla,
    TypeSpec,
    Mjs,
    #[serde(alias = "sh")]
    Shell,
}

/// A group of source files one adapter reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub adapter: Adapter,
    pub globs: Vec<String>,
    /// The attribute paths that make a Rust fn a test.
    #[serde(default = "default_attributes", rename = "test-attributes")]
    pub test_attributes: Vec<String>,
    /// Opening words that identify a case line in a `shell` source.
    #[serde(default, rename = "case-words")]
    pub case_words: Vec<String>,
}

fn default_attributes() -> Vec<String> {
    vec!["test".to_string(), "tokio::test".to_string()]
}

/// The parsed `anchr.toml`. Every path and glob is relative to the file's directory.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub pages: Vec<String>,
    pub baseline: String,
    #[serde(default)]
    pub junit: Vec<String>,
    #[serde(default, rename = "source")]
    pub sources: Vec<Source>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        for source in &config.sources {
            if source.adapter == Adapter::Shell && source.case_words.is_empty() {
                return Err("`shell` source requires non-empty `case-words`".to_string());
            }
        }
        Ok(config)
    }

    /// Reads the config at `path`; its directory is the project root.
    pub fn load(path: &Path) -> Result<(Self, PathBuf), String> {
        let text =
            fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let config = Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let root = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Ok((config, root.to_path_buf()))
    }
}

/// The files under `root` that `patterns` match, as sorted paths relative to `root` with `/`
/// separators. A pattern that matches no file is an error: a mistyped glob would pass everything.
pub fn expand(root: &Path, patterns: &[String]) -> Result<Vec<String>, String> {
    let prefix = glob::Pattern::escape(&root.to_string_lossy());
    let mut found = Vec::new();
    for pattern in patterns {
        let paths = glob::glob(&format!("{prefix}/{pattern}"))
            .map_err(|e| format!("glob `{pattern}`: {e}"))?;
        let before = found.len();
        for path in paths.flatten().filter(|p| p.is_file()) {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            found.push(
                relative
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
        if found.len() == before {
            return Err(format!("glob `{pattern}` matches no file"));
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}
