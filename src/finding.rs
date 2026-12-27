//! A problem `anchr check` or `anchr evidence` reports, one line each.

use std::fmt;

/// A finding at a line of a file, the file relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl Finding {
    pub fn new(file: &str, line: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            0 => write!(f, "{}: {}", self.file, self.message),
            line => write!(f, "{}:{line}: {}", self.file, self.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_prints_its_place_then_its_message() {
        assert_eq!(
            Finding::new("a/b.md", 7, "bad").to_string(),
            "a/b.md:7: bad"
        );
        assert_eq!(
            Finding::new("junit.xml", 0, "bad").to_string(),
            "junit.xml: bad"
        );
    }
}
