//! Keyword separators for numbered Soulshift clauses.
pub(super) fn is_keyword_part(part: &str, keywords: &[String]) -> bool {
    keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case(part))
        || super::devour::is_keyword_part(part, keywords)
        || super::is_numbered_keyword(part, "Soulshift", keywords)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn soulshift_separators_preserve_numbers_and_nonkeyword_clauses() {
        let keywords = vec!["Soulshift".into()];
        let normalize =
            |text| super::super::normalize_oracle_for_comparison(text, &keywords).unwrap();
        assert_eq!(
            normalize("Soulshift 4, soulshift 4"),
            normalize("Soulshift 4\nSoulshift 4")
        );
        assert_ne!(
            normalize("Soulshift 3, soulshift 4"),
            normalize("Soulshift 4\nSoulshift 4")
        );
        assert_eq!(
            normalize("Soulshift 4, draw a card."),
            "Soulshift 4, draw a card."
        );
        assert!(!super::is_keyword_part("Soulshift 4 extra", &keywords));
    }
}
