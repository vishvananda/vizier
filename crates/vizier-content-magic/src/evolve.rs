//! Evolve's canonical typed comparison and exact keyword recognition.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

/// The intervening comparison reads the source and the captured entering incarnation.
#[must_use]
pub fn evolve_condition_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let entering = Register::new(1, ValueType::Object);
    let mut operations = Vec::new();
    for (index, kind) in [(0, QueryKind::ObjectPower), (1, QueryKind::ObjectToughness)] {
        let own = Register::new(2 + index * 3, ValueType::Int);
        let other = Register::new(3 + index * 3, ValueType::Int);
        let greater = Register::new(4 + index * 3, ValueType::Bool);
        operations.extend([
            Operation::Query {
                out: own,
                kind,
                inputs: vec![source],
            },
            Operation::Query {
                out: other,
                kind,
                inputs: vec![entering],
            },
            Operation::CompareInt {
                out: greater,
                left: other,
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
        parameters: vec![source, entering],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations,
    }
}

#[must_use]
pub fn is_evolve_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let expected = TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: trigger.condition_program,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetPredicate::PermanentTypes(vec![creature])),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: true,
        subject: TriggerSubject::Any,
        captures: Vec::new(),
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
            != Some(&evolve_condition_program())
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
