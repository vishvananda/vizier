//! The shortened personal name retained by a printed self-reference (CR 201.5c).
/// Return the personal name before a comma or a descriptive title.
#[must_use]
pub fn short_card_name(name: &str) -> &str {
    name.split_once(", ")
        .or_else(|| name.split_once(" of the "))
        .or_else(|| name.split_once(" the "))
        .map_or(name, |(short, _)| short)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn shortened_names_preserve_personal_names_and_remove_titles() {
        for (name, expected) in [
            ("Generic Steward", "Generic Steward"),
            ("Generic, Court Steward", "Generic"),
            ("Generic the Steward", "Generic"),
            ("Generic of the Court", "Generic"),
        ] {
            assert_eq!(super::short_card_name(name), expected);
        }
    }
}
