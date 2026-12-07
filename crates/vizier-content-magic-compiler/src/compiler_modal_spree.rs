//! Spree composes ordinary modes with mandatory per-mode additional mana costs.
#[cfg(test)]
#[path = "compiler_modal_spree_tests.rs"]
pub(crate) mod tests;

pub(crate) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    abilities: &[crate::compiler::CompiledAbility],
) {
    if abilities.iter().any(|ability| {
        ability
            .spec
            .mode_choice
            .as_ref()
            .is_some_and(|choice| !choice.extension.spree_costs.is_empty())
    }) {
        card.keywords.retain(|keyword| keyword != "Spree");
    }
}
