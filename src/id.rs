//! The requirement id grammar: dotted lowercase, `[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*`.

/// Whether `id` is a well-formed requirement id.
pub fn is_valid(id: &str) -> bool {
    !id.is_empty() && id.split('.').all(is_segment)
}

fn is_segment(segment: &str) -> bool {
    let mut chars = segment.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The id without its last segment: the requirement a sub-id is a case of.
pub fn parent(id: &str) -> Option<&str> {
    id.rsplit_once('.').map(|(parent, _)| parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_lowercase_ids_are_valid() {
        for id in [
            "a",
            "gate.junit",
            "account.open-cap.funded-refused",
            "a1.b-2",
        ] {
            assert!(is_valid(id), "{id}");
        }
    }

    #[test]
    fn malformed_ids_are_refused() {
        for id in [
            "", ".", "a.", ".a", "a..b", "A", "a.B", "1a", "a.1b", "-a", "a_b", "a b", "a.b ", "é",
        ] {
            assert!(!is_valid(id), "{id:?}");
        }
    }

    #[test]
    fn parent_drops_the_last_segment() {
        assert_eq!(parent("a.b.c"), Some("a.b"));
        assert_eq!(parent("a.b"), Some("a"));
        assert_eq!(parent("a"), None);
    }
}
