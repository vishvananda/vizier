//! Syntax labels preserve how a source creature is named in a conditional modifier.
#[cfg(test)]
pub(crate) fn source_syntax(card_name: &str, subject: &str) -> Option<&'static str> {
    if subject == card_name {
        Some("static.conditional_permanent_set_named")
    } else if card_name.split_once(", ").map(|(short, _)| short) == Some(subject) {
        Some("static.conditional_permanent_set_short_named")
    } else {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn named_modifiers_preserve_full_and_short_source_names() {
        let name = "Generic Reader, Elder";
        for (subject, expected) in [
            (name, Some("static.conditional_permanent_set_named")),
            (
                "Generic Reader",
                Some("static.conditional_permanent_set_short_named"),
            ),
            ("Generic", None),
            ("Generic Reader, Younger", None),
        ] {
            assert_eq!(super::source_syntax(name, subject), expected);
        }
    }
}
