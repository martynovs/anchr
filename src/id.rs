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
