//! Decode mentor from its entire executable contract, never keyword metadata alone.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, CounterKind, DefinitionCatalog,
    SourceTapCondition, TargetCharacteristic, TargetCharacteristicComparison, TargetChooser,
    TargetComparison, TargetControllerRelation, TargetGroupDefinition, TargetOwnerRelation,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, ValueType};

#[must_use]
pub fn is_mentor_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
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
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    let target = TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 1,
        maximum: 1,
        distinct: true,
        chooser: TargetChooser::AbilityController,
        predicate: TargetPredicate::PermanentCharacteristics {
            required_types: vec![creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetControllerRelation::Any,
            owner: TargetOwnerRelation::Any,
            nontoken: false,
            attacking: Some(true),
            exclude_source: false,
            comparisons: vec![TargetCharacteristicComparison {
                target: TargetCharacteristic::Power,
                comparison: TargetComparison::LessThan,
                source: TargetCharacteristic::Power,
            }],
        },
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&trigger)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.targets.as_slice() != [target]
        || !ability.static_contributions.is_empty()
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
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: counter,
            value: counter_tag,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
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
        && program.required_capabilities
            == BTreeSet::from([
                Capability::TargetValidation,
                Capability::CounterChangeProposal,
            ])
        && target.value_type == ValueType::Target
        && target == validated
        && *counter_tag == CounterKind::PlusOnePlusOne.runtime_tag()
        && inputs.as_slice() == [*target, *counter, *amount]
}
