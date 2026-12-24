//! Immutable admission of one tap-to-deal-one-damage program. This classifies
//! compiled inputs; execution still belongs to the production ability engine.

use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, ActivationAuthority, ActivationSourceDisposition,
    ActivationTiming, ActivationTracking, CardDefId, TargetChooser, TargetPredicate,
};
use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, ValueType};

use crate::CardPack;

pub(super) fn admitted(pack: &CardPack, definition: CardDefId) -> bool {
    let abilities = pack.abilities(definition);
    let [ability] = abilities.as_slice() else {
        return false;
    };
    metadata(pack, ability) && program(pack, ability)
}

fn metadata(pack: &CardPack, ability: &AbilityDefinition) -> bool {
    let Some(activation) = &ability.activation else {
        return false;
    };
    let [target] = ability.targets.as_slice() else {
        return false;
    };
    ability.kind == AbilityKind::Activated
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && activation
            .mana_cost
            .and_then(|cost| pack.catalog().cost(cost))
            .is_some_and(|cost| cost.symbols.is_empty())
        && activation.cost_adjustment.is_none()
        && activation.taps_source
        && activation.source_disposition == ActivationSourceDisposition::None
        && activation.source_counter_cost.is_none()
        && !activation.is_mana_ability
        && activation.mana_kind_choices.is_empty()
        && activation.mana_spend_restrictions.is_empty()
        && activation.timing == ActivationTiming::Any
        && activation.conditions.is_empty()
        && activation.tracking == ActivationTracking::None
        && activation.authority == ActivationAuthority::Controller
        && target.minimum == 1
        && target.maximum == 1
        && target.predicate == TargetPredicate::Any
        && target.distinct
        && target.chooser == TargetChooser::AbilityController
        && ability.additional_costs.is_empty()
        && ability.target_count_cost_increase.is_none()
        && ability.variable_mana_requirement.is_none()
        && ability.variable_maximum.is_none()
        && ability.trigger.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.resolution_objects.is_empty()
        && ability.resolution_mana_spend_restrictions.is_empty()
        && ability.static_contributions.is_empty()
        && ability.mode_choice.is_none()
        && ability.traits.is_empty()
        && ability.captures.is_empty()
        && ability.link.is_none()
        && ability.token_definitions.is_empty()
        && ability.programs.condition.is_none()
        && ability.programs.cost.is_none()
        && ability.programs.replacement.is_none()
        && ability.programs.continuous.is_empty()
}

fn program(pack: &CardPack, ability: &AbilityDefinition) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| pack.catalog().program(id))
    else {
        return false;
    };
    let [parameter] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && parameter.value_type == ValueType::Target
        && target == parameter
        && amount.value_type == ValueType::Int
        && amount != target
        && inputs.as_slice() == [*target, *amount]
        && program.captures.is_empty()
        && program.required_capabilities
            == [Capability::TargetValidation, Capability::DamageProposal]
                .into_iter()
                .collect()
}

#[cfg(test)]
#[path = "fixed_damage_profile_tests.rs"]
mod tests;
