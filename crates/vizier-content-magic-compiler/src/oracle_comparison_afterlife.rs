//! Keyword separators for numbered Afterlife clauses.

pub(super) fn is_keyword_part(part: &str, keywords: &[String]) -> bool {
    super::is_numbered_keyword(part, "Afterlife", keywords)
}
