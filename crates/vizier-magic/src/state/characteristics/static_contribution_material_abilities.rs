//! Ability-layer contributions select material collections through their typed owners.
use super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
    ObjectId, StaticOperation,
};

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    match contribution.operation {
        StaticOperation::GrantActivatedAbilitiesFromCraftedExile => {
            crate::state::craft::apply_abilities(state, catalog, rules, object, current)
        }
        StaticOperation::GrantActivatedAbilitiesFromLinkedExile => {
            let ability = catalog
                .ability(contribution.source_ability)
                .ok_or(CharacteristicError::UnknownAbility)?;
            let link = ability.link.ok_or(CharacteristicError::UnknownAbility)?;
            crate::state::imprint::apply(state, catalog, rules, object, link.group, current)
        }
        StaticOperation::GrantActivatedAbilitiesFromAllGraveyards => {
            super::graveyard_abilities::apply_creature(state, catalog, rules, object, current)
        }
        _ => Err(CharacteristicError::UnknownEffectOperation),
    }
}
