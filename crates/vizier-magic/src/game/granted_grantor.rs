//! The permanent that grants a triggered ability, which the ability names
//! (rules 113.7a and 201.5a). It is captured as the ability triggers, after
//! the values of the event, one for each grant.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use super::triggers::ObservedTrigger;
use crate::state::{CharacteristicRules, MagicState, ObjectReference, TypedValue};
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog, granting_object};

/// Whether the resolution of this ability reads its grantor.
pub(super) fn names(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| granting_object::parameter(program).is_some())
}

/// Give each observed trigger that names its grantor the grant it came from.
/// Two grants of one ability are two instances, and each names its own. Work is
/// linear in the observed triggers that name a grantor, times their number.
pub(super) fn bind(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    observed: &mut [ObservedTrigger],
) -> Result<(), EngineFault> {
    for index in 0..observed.len() {
        let (before, rest) = observed.split_at_mut(index);
        let Some(trigger) = rest.first_mut() else {
            break;
        };
        if !names(catalog, &trigger.ability) {
            continue;
        }
        let ObjectReference::Live(source) = trigger.source else {
            return Err(EngineFault::Characteristics);
        };
        let earlier = before
            .iter()
            .filter(|other| {
                other.ability.id == trigger.ability.id && other.source == trigger.source
            })
            .count();
        let origins = crate::state::characteristics::static_grant_sources(
            state,
            catalog,
            rules,
            source,
            trigger.ability.id,
        )
        .map_err(|_| EngineFault::Characteristics)?;
        let origin = earlier
            .checked_rem(origins.len())
            .and_then(|place| origins.get(place))
            .copied()
            .unwrap_or(source);
        trigger
            .captured
            .push(TypedValue::Object(ObjectReference::Live(origin)));
    }
    Ok(())
}
