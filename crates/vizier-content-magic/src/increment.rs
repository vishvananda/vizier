//! Increment's canonical typed comparison and exact keyword recognition.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

/// Rechecks current source characteristics against the immutable actual casting payment.
#[must_use]
pub fn increment_condition_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let paid = Register::new(1, ValueType::Int);
    let mut operations = Vec::new();
    for (index, kind) in [(0, QueryKind::ObjectPower), (1, QueryKind::ObjectToughness)] {
        let own = Register::new(2 + index * 3, ValueType::Int);
        let greater = Register::new(4 + index * 3, ValueType::Bool);
        operations.extend([
            Operation::Query {
                out: own,
                kind,
                inputs: vec![source],
            },
            Operation::CompareInt {
                out: greater,
                left: paid,
                right: own,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: greater,
                then_operations: vec![Operation::Return],
                else_operations: Vec::new(),
            },
        ]);
    }
    operations.push(Operation::Fail { code: 1 });
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, paid],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations,
    }
}

#[must_use]
pub fn is_increment_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let expected = TriggerDefinition {
        event: TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: trigger.condition_program,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Any,
        captures: vec![crate::TriggerCapture::SpellManaSpent],
        observation_condition: None,
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || **trigger != expected
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.traits != [crate::AbilityTrait::TriggeredAbility].into()
        || !ability.captures.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                condition: trigger.condition_program,
                ..AbilityPrograms::default()
            })
        || trigger.condition_program.and_then(|id| catalog.program(id))
            != Some(&increment_condition_program())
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
            value,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    source.value_type == ValueType::Target
        && *value == crate::CounterKind::PlusOnePlusOne.runtime_tag()
        && inputs.as_slice() == [*source, *counter, *amount]
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && program.required_capabilities == [Capability::CounterChangeProposal].into()
}
