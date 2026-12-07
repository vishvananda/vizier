//! Keyword separators for numbered Amplify and Devour clauses.

pub(super) fn is_keyword_part(part: &str, keywords: &[String]) -> bool {
    let part = part.strip_suffix('.').unwrap_or(part);
    super::is_numbered_keyword(part, "Amplify", keywords)
        || super::is_numbered_keyword(part, "Devour", keywords)
}
