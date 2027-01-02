//! "Whenever you tap a permanent for {C}, add an additional {C}" (rule 106.12).
//!
//! Only the tap itself knows what it produced, so only a triggered mana ability
//! that asks nothing can read the kind (rules 605.1b and 605.4a).

use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerEventKind,
};
use vizier_rules::ValueType;

pub(crate) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = ability.trigger.as_ref().filter(|trigger| {
        matches!(
            trigger.activation_kind_filter,
            TriggerActivationKindFilter::ManaOfKind(_)
        )
    }) else {
        return true;
    };
    trigger.event == TriggerEventKind::AbilityActivated
        && trigger.additional_events.is_empty()
        && trigger.activation_cost_filter == TriggerActivationCostFilter::TapsSource
        && trigger.captures.is_empty()
        && ability.traits.contains(&AbilityTrait::ManaAbility)
        && !ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                matches!(program.parameters.as_slice(), [player]
                    if player.value_type == ValueType::Player)
            })
}
