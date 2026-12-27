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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const FULL: &str = r#"
pages = ["handbook/**/*.md"]
baseline = "just/anchr/baseline.txt"
junit = ["target/**/junit.xml"]

[[source]]
adapter = "rust"
globs = ["crates/*/src/**/*.rs"]

[[source]]
adapter = "rust"
globs = ["dtest/**/*.rs"]
test-attributes = ["test", "quint_run"]
"#;

    #[test]
    fn full_config_is_read_with_default_attributes() {
        let config = Config::parse(FULL).unwrap();
        assert_eq!(config.pages, ["handbook/**/*.md"]);
        assert_eq!(config.baseline, "just/anchr/baseline.txt");
        assert_eq!(config.junit, ["target/**/junit.xml"]);
        assert_eq!(config.sources.len(), 2);
        assert_eq!(config.sources[0].test_attributes, ["test", "tokio::test"]);
        assert_eq!(config.sources[1].test_attributes, ["test", "quint_run"]);
        assert_eq!(config.sources[0].adapter, Adapter::Rust);
    }

    #[test]
    fn junit_and_sources_are_optional() {
        let config = Config::parse("pages = [\"a.md\"]\nbaseline = \"b.txt\"\n").unwrap();
        assert!(config.junit.is_empty() && config.sources.is_empty());
    }

    #[test]
    fn missing_keys_unknown_keys_and_unknown_adapters_are_refused() {
        let _ = Config::parse("baseline = \"b\"\n").unwrap_err();
        let _ = Config::parse("pages = []\n").unwrap_err();
        let _ = Config::parse("pages = []\nbaseline = \"b\"\nbaselne = \"c\"\n").unwrap_err();
        let adapter = "pages = []\nbaseline = \"b\"\n[[source]]\nadapter = \"cobol\"\nglobs = []\n";
        let _ = Config::parse(adapter).unwrap_err();
        let key =
            "pages = []\nbaseline = \"b\"\n[[source]]\nadapter = \"rust\"\nglobs = []\nglob = []\n";
        let _ = Config::parse(key).unwrap_err();
    }

    #[test]
    fn load_takes_the_config_directory_as_the_root() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("anchr.toml"),
            "pages = [\"a.md\"]\nbaseline = \"b\"\n",
        )
        .unwrap();
        let (_, root) = Config::load(&dir.path().join("anchr.toml")).unwrap();
        assert_eq!(root, dir.path());
        assert!(
            Config::load(&dir.path().join("none.toml"))
                .unwrap_err()
                .contains("cannot read")
        );
    }

    #[test]
    fn expand_gives_sorted_relative_files_and_refuses_a_glob_that_matches_nothing() {
        let dir = TempDir::new().unwrap();
        for file in ["b/two.md", "a/one.md", "a/deep/three.md", "a/skip.txt"] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let found = expand(dir.path(), &["**/*.md".to_string()]).unwrap();
        assert_eq!(found, ["a/deep/three.md", "a/one.md", "b/two.md"]);
        let err = expand(
            dir.path(),
            &["a/*.md".to_string(), "nothing/*.md".to_string()],
        )
        .unwrap_err();
        assert_eq!(err, "glob `nothing/*.md` matches no file");
    }

    #[test]
    fn expand_works_under_a_root_with_glob_characters() {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("[x]");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.md"), "").unwrap();
        assert_eq!(expand(&root, &["*.md".to_string()]).unwrap(), ["a.md"]);
    }

    #[test]
    fn all_adapters_and_shell_case_words_are_parsed() {
        let text = r#"
pages = ["docs/*.md"]
baseline = "b.txt"

[[source]]
adapter = "typescript"
globs = ["web/**/*.test.ts"]

[[source]]
adapter = "quint"
globs = ["specs/*.qnt"]

[[source]]
adapter = "tla+"
globs = ["specs/*.tla"]

[[source]]
adapter = "typespec"
globs = ["api/*.tsp"]

[[source]]
adapter = "mjs"
globs = ["scripts/*.mjs"]

[[source]]
adapter = "shell"
globs = ["scripts/*.sh"]
case-words = ["check_case", "run_case"]
"#;
        let config = Config::parse(text).unwrap();
        let adapters: Vec<Adapter> = config.sources.iter().map(|s| s.adapter).collect();
        assert_eq!(
            adapters,
            [
                Adapter::TypeScript,
                Adapter::Quint,
                Adapter::Tla,
                Adapter::TypeSpec,
                Adapter::Mjs,
                Adapter::Shell,
            ]
        );
        assert_eq!(config.sources[5].case_words, ["check_case", "run_case"]);

        let missing_words = "pages = [\"a.md\"]\nbaseline = \"b.txt\"\n[[source]]\nadapter = \"shell\"\nglobs = [\"a.sh\"]\n";
        assert!(
            Config::parse(missing_words)
                .unwrap_err()
                .contains("case-words")
        );
    }
}
