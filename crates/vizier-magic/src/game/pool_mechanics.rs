//! Typed immutable pool checks shared by bounded consumers.

use vizier_content_magic::{AbilityKind, ActivationSourceDisposition, CardDefId};
use vizier_rules::{ActionKind, Operation};

pub(super) fn basic_mana_only(pack: &crate::CardPack, id: CardDefId) -> bool {
    let abilities = pack.abilities(id);
    let [ability] = abilities.as_slice() else {
        return false;
    };
    let Some(activation) = &ability.activation else {
        return false;
    };
    if ability.kind != AbilityKind::Activated
        || !activation.is_mana_ability
        || !activation.taps_source
        || activation.mana_cost.is_some()
        || activation.cost_adjustment.is_some()
        || activation.source_disposition != ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || !activation.conditions.is_empty()
        || !activation.mana_kind_choices.is_empty()
        || !activation.mana_spend_restrictions.is_empty()
        || !ability.additional_costs.is_empty()
        || ability.trigger.is_some()
        || ability.target_count_cost_increase.is_some()
        || ability.variable_mana_requirement.is_some()
        || ability.variable_maximum.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || !ability.captures.is_empty()
        || ability.link.is_some()
        || !ability.token_definitions.is_empty()
        || ability.programs.condition.is_some()
        || ability.programs.cost.is_some()
        || ability.programs.replacement.is_some()
        || !ability.programs.continuous.is_empty()
    {
        return false;
    }
    ability
        .programs
        .resolution
        .and_then(|id| pack.catalog().program(id))
        .is_some_and(|program| {
            // Permit only fixed mana emission. No branches, native calls, zone
            // moves, ownership actions, or other proposals can hide in this pool.
            !program.operations.is_empty()
                && program.operations.iter().all(|operation| {
                    matches!(
                        operation,
                        Operation::ConstInt { .. }
                            | Operation::Return
                            | Operation::ApplyAction {
                                kind: ActionKind::AddResource,
                                ..
                            }
                    )
                })
        })
}
