//! Decode training from its entire executable contract, never keyword metadata alone.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, CounterKind, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, ValueType};

#[must_use]
pub fn is_training_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let trigger = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::SourceWithGreaterPowerAttacker,
        captures: Vec::new(),
        observation_condition: None,
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&trigger)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.traits != [crate::AbilityTrait::TriggeredAbility].into()
        || !ability.captures.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
    {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: counter,
            value: counter_tag,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && program.required_capabilities == BTreeSet::from([Capability::CounterChangeProposal])
        && source.value_type == ValueType::Target
        && *counter_tag == CounterKind::PlusOnePlusOne.runtime_tag()
        && inputs.as_slice() == [*source, *counter, *amount]
}
