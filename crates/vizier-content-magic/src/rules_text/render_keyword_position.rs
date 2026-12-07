use crate::{AdditionalCostDefinition, DefinitionCatalog};

/// Intrinsic keywords occupy the first gap in the printed typed clause ordinals.
/// Parameterized hand keywords and cast-trigger keywords retain their printed
/// position relative to the intrinsic keyword block.
pub(super) fn position(
    catalog: &DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
) -> Option<usize> {
    let definitions = abilities
        .iter()
        .map(|id| catalog.ability(*id))
        .collect::<Option<Vec<_>>>()?;
    if !definitions.iter().any(|ability| {
        crate::mobilize_count(catalog, ability).is_some()
            || ability
                .additional_costs
                .iter()
                .any(|cost| matches!(cost, AdditionalCostDefinition::ForecastReveal { .. }))
            || crate::is_myriad_keyword(catalog, ability)
            || ability.additional_costs
                == [AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker]
            || catalog
                .registries
                .mechanics
                .get(ability.mechanic)
                .is_some_and(|entry| entry.external_id == "casting.cascade")
    }) {
        return None;
    }
    Some(
        definitions
            .iter()
            .enumerate()
            .take_while(|(index, ability)| usize::try_from(ability.ordinal).ok() == Some(*index))
            .count(),
    )
}
