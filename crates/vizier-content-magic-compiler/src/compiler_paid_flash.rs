//! Optional additional mana for instant timing, independent of the spell's body.
pub(super) fn printed_additional_mana(line: &str) -> Option<&str> {
    let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(line.trim());
    if !cursor.take("You may cast ") {
        return None;
    }
    let subject = cursor.take_until(" as though it had flash ")?;
    if ![
        "this creature",
        "this artifact",
        "this permanent",
        "this spell",
        "this enchantment",
        "it",
    ]
    .iter()
    .any(|reference| subject.eq_ignore_ascii_case(reference))
        || !cursor.take("if you pay ")
    {
        return None;
    }
    cursor.take_remaining().strip_suffix(" more to cast it.")
}

#[cfg(test)]
#[path = "compiler_paid_flash_tests.rs"]
pub(crate) mod tests;
