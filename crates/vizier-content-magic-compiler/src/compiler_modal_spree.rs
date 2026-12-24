//! Spree composes ordinary modes with mandatory per-mode additional mana costs.
#[cfg(test)]
#[path = "compiler_modal_spree_tests.rs"]
pub(crate) mod tests;

/// The names that a tiered face prints before its mode costs. They mean
/// nothing to the rules (rule 702.183a), but the source lists them as
/// keywords, so the reading of the face owns them as labels. A face without
/// a tiered ability has none.
pub(crate) fn tier_names<'a>(
    abilities: &[oracle_ir_grammar::model::ir::Ability],
    oracle_text: &'a str,
) -> impl Iterator<Item = &'a str> {
    use oracle_ir_grammar::model::ir::Ability;
    let tiered = abilities.iter().any(|mut ability| {
        while let Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        matches!(ability, Ability::Tiered { .. })
    });
    oracle_text
        .lines()
        .filter(move |_| tiered)
        .filter_map(|line| line.strip_prefix("\u{2022} "))
        .filter_map(|mode| mode.split_once(" \u{2014} "))
        .map(|(name, _)| name)
}

pub(crate) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    abilities: &[crate::compiler::CompiledAbility],
) {
    // Tiered chooses one costed mode; spree may choose every mode.
    for choice in abilities
        .iter()
        .filter_map(|ability| ability.spec.mode_choice.as_ref())
        .filter(|choice| !choice.extension.spree_costs.is_empty())
    {
        let lowered = if choice.maximum == 1 {
            "Tiered"
        } else {
            "Spree"
        };
        card.keywords.retain(|keyword| keyword != lowered);
    }
}
