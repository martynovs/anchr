//! `anchr.toml`: where the pages, the sources, the JUnit files and the baseline are.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The language adapter that reads a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Adapter {
    Rust,
    #[serde(alias = "cs", alias = "c#")]
    CSharp,
    #[serde(alias = "ts", alias = "js", alias = "javascript", alias = "mjs")]
    TypeScript,
    Quint,
    #[serde(alias = "tla+", alias = "tlaplus")]
    Tla,
    TypeSpec,
    #[serde(alias = "sh")]
    Shell,
}

impl Adapter {
    /// Infers the adapter from a file's extension.
    pub fn from_path(path: &str) -> Option<Self> {
        let ext = Path::new(path).extension()?.to_str()?;
        match ext.to_ascii_lowercase().as_str() {
            "rs" => Some(Self::Rust),
            "cs" => Some(Self::CSharp),
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Some(Self::TypeScript),
            "qnt" => Some(Self::Quint),
            "tla" | "cfg" => Some(Self::Tla),
            "tsp" => Some(Self::TypeSpec),
            "sh" | "bash" => Some(Self::Shell),
            _ => None,
        }
    }

    /// Default test attributes when `test-attributes` is not explicitly configured.
    pub fn default_attributes(self) -> Vec<String> {
        match self {
            Self::Rust => vec!["test".to_string(), "tokio::test".to_string()],
            Self::CSharp => [
                "Fact",
                "Theory",
                "Test",
                "TestCase",
                "TestCaseSource",
                "TestMethod",
                "DataTestMethod",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            _ => Vec::new(),
        }
    }
}

/// A group of source files with optional adapter override or per-group settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(default)]
    pub adapter: Option<Adapter>,
    pub globs: Vec<String>,
    /// The attribute paths that make a Rust fn or C# method a test.
    #[serde(default, rename = "test-attributes")]
    pub test_attributes: Vec<String>,
    /// Opening words that identify a case line in a `shell` source.
    #[serde(default, rename = "case-words")]
    pub case_words: Vec<String>,
    /// Optional JUnit globs covering this source group: when a matching report is non-empty,
    /// tests in omitted files evaluate as `no-evidence` instead of `not-evaluated`.
    #[serde(default)]
    pub junit: Vec<String>,
}

/// Supported git forge URL layouts for source file links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    GitHub,
    GitLab,
    #[serde(alias = "forgejo", alias = "codeberg")]
    Gitea,
    Bitbucket,
}

/// Optional git forge configuration for linking source locations and selecting CI branches.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forge {
    /// Repository web URL (e.g. `https://github.com/owner/repo`).
    pub url: String,
    /// Default branch for source links and CI artifact lookup (defaults to `"main"`).
    #[serde(default = "default_branch")]
    pub branch: String,
    /// Optional explicit forge kind; inferred from `url` when omitted.
    #[serde(default)]
    pub kind: Option<ForgeKind>,
}

fn default_branch() -> String {
    "main".to_string()
}

impl Forge {
    /// Returns the effective branch (CLI override if provided, otherwise configured `branch`).
    pub fn effective_branch<'a>(&'a self, override_branch: Option<&'a str>) -> &'a str {
        override_branch.unwrap_or(&self.branch)
    }

    /// Infers the forge kind from `url` when not explicitly configured.
    pub fn resolved_kind(&self) -> ForgeKind {
        if let Some(kind) = self.kind {
            return kind;
        }
        let lower = self.url.to_ascii_lowercase();
        if lower.contains("gitlab") {
            ForgeKind::GitLab
        } else if lower.contains("codeberg.org") || lower.contains("gitea") {
            ForgeKind::Gitea
        } else if lower.contains("bitbucket") {
            ForgeKind::Bitbucket
        } else {
            ForgeKind::GitHub
        }
    }

    /// Builds a clickable URL pointing at `file` and 1-based `line` on `branch`.
    pub fn file_url(&self, file: &str, line: usize, override_branch: Option<&str>) -> String {
        let base = self.url.trim_end_matches('/').trim_end_matches(".git");
        let branch = self.effective_branch(override_branch);
        let path = file.trim_start_matches('/');
        match self.resolved_kind() {
            ForgeKind::GitHub => format!("{base}/blob/{branch}/{path}#L{line}"),
            ForgeKind::GitLab => format!("{base}/-/blob/{branch}/{path}#L{line}"),
            ForgeKind::Gitea => format!("{base}/src/branch/{branch}/{path}#L{line}"),
            ForgeKind::Bitbucket => format!("{base}/src/{branch}/{path}#lines-{line}"),
        }
    }
}

/// The parsed `anchr.toml`. Every path and glob is relative to the file's directory.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub pages: Vec<String>,
    #[serde(default)]
    pub baseline: Option<String>,
    #[serde(default, rename = "carried-by")]
    pub carried_by: Option<String>,
    #[serde(default)]
    pub junit: Vec<String>,
    #[serde(default)]
    pub forge: Option<Forge>,
    /// Flat source globs whose adapter is inferred from each file's extension.
    #[serde(default, rename = "sources")]
    pub globs: Vec<String>,
    /// Optional `[[source]]` groups for per-glob options (`case-words`, `test-attributes`) or
    /// explicit `adapter` overrides.
    #[serde(default, rename = "source")]
    pub sources: Vec<Source>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if let Some(forge) = &config.forge
            && forge.url.trim().is_empty()
        {
            return Err("`forge.url` must not be empty".to_string());
        }
        for source in &config.sources {
            if source.adapter == Some(Adapter::Shell) && source.case_words.is_empty() {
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

/// Expands one level (recursively) of `{a,b}` or `{,x}` brace patterns.
fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_string()];
    };
    let rest = pattern.get(open + 1..).unwrap_or("");
    let Some(rel_close) = rest.find('}') else {
        return vec![pattern.to_string()];
    };
    let prefix = pattern.get(..open).unwrap_or("");
    let inside = rest.get(..rel_close).unwrap_or("");
    let suffix = rest.get(rel_close + 1..).unwrap_or("");
    let mut out = Vec::new();
    for alt in inside.split(',') {
        for tail in expand_braces(suffix) {
            out.push(format!("{prefix}{alt}{tail}"));
        }
    }
    out
}

/// The files under `root` that `patterns` match, as sorted paths relative to `root` with `/`
/// separators. Supports `{a,b}` / `{,x}` brace expansion. A pattern that matches no file is an
/// error: a mistyped glob would pass everything.
pub fn expand(root: &Path, patterns: &[String]) -> Result<Vec<String>, String> {
    let prefix = glob::Pattern::escape(&root.to_string_lossy());
    let mut found = Vec::new();
    for pattern in patterns {
        let before = found.len();
        for variant in expand_braces(pattern) {
            let paths = glob::glob(&format!("{prefix}/{variant}"))
                .map_err(|e| format!("glob `{pattern}`: {e}"))?;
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
        }
        if found.len() == before {
            return Err(format!("glob `{pattern}` matches no file"));
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}
