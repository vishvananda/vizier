//! Escalate attaches a repeatable additional cost to the ordinary mode choice.
pub(crate) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    abilities: &[crate::compiler::CompiledAbility],
) {
    if abilities.iter().any(|ability| {
        ability
            .spec
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.extension.escalate.is_some())
    }) {
        card.keywords.retain(|keyword| keyword != "Escalate");
    }
}

#[cfg(test)]
#[path = "compiler_modal_escalate_tests.rs"]
pub(crate) mod tests;
