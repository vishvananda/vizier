//! CR 701.28: convert is transform vocabulary, not a second face-change rule.

/// Preserve the same typed name-reference traits used by other source verbs.
pub(crate) fn reference_trait(source: &str, name: &str) -> Option<crate::AbilityTrait> {
    let (_, clause) = source
        .rsplit_once("convert ")
        .or_else(|| source.rsplit_once("Convert "))?;
    let (subject, _) = clause.split_once('.')?;
    let subject = subject
        .split_once(", then ")
        .map_or(subject, |(subject, _)| subject);
    if subject == name {
        Some(crate::AbilityTrait::CardNameSelfReference)
    } else if name
        .split(',')
        .next()
        .is_some_and(|short| short != name && short == subject)
    {
        Some(crate::AbilityTrait::ShortCardNameSelfReference)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "compiler_convert_tests.rs"]
pub(crate) mod tests;
