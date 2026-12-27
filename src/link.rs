//! A link from a source marker to a test or recorded proof.

/// A requirement a test or proof verifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    /// The file and line of the marker.
    pub file: String,
    pub line: usize,
    /// The test's binary or suite id (for runners), or adapter kind (for recorded proofs).
    pub binary: String,
    /// The test's name (for runners), or declaration name (for recorded proofs).
    pub name: String,
    /// Whether this link is a recorded proof (linked, never run against JUnit).
    pub recorded: bool,
    /// Whether `binary` is a file path that may match a JUnit suite by path suffix.
    pub path_suite: bool,
    /// Optional JUnit globs for the link's source group (when a matching report is non-empty,
    /// an omitted file evaluates as `no-evidence`).
    pub report_globs: Vec<String>,
}

impl Link {
    /// A link to a runnable test whose suite id matches JUnit verbatim (e.g. Rust nextest).
    pub fn test(
        id: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        binary: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            file: file.into(),
            line,
            binary: binary.into(),
            name: name.into(),
            recorded: false,
            path_suite: false,
            report_globs: Vec::new(),
        }
    }

    /// A link to a runnable test whose suite id is a file path that a runner may shorten
    /// relative to its working directory or `testDir` (e.g. bun test, Playwright).
    pub fn path_test(
        id: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        suite: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            file: file.into(),
            line,
            binary: suite.into(),
            name: name.into(),
            recorded: false,
            path_suite: true,
            report_globs: Vec::new(),
        }
    }

    /// A link to a recorded proof that no test runner reports.
    pub fn recorded(
        id: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        kind: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            file: file.into(),
            line,
            binary: kind.into(),
            name: name.into(),
            recorded: true,
            path_suite: false,
            report_globs: Vec::new(),
        }
    }
}

/// The id of a comment that is exactly `r[verify <id>]`.
pub fn verify_marker(comment: &str) -> Option<&str> {
    comment.strip_prefix("r[verify ")?.strip_suffix(']')
}
