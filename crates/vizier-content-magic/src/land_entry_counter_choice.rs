//! Typed resolution for an observed battlefield actor's optional counter payment.
use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, IterationAuthority, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, CounterKind, DefinitionCatalog, PermanentType,
    TargetPredicate, TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerSubject,
};

#[must_use]
pub fn ability_amount(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<i64> {
    let trigger = ability.trigger.as_ref()?;
    let choice = ability.resolution_object_choice.as_ref()?;
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.exclude_source
        || trigger.captures != [TriggerCapture::BattlefieldEntryActor]
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || !matches!(&trigger.object_filter, Some(TargetPredicate::PermanentSubtypes(types)) if types.len() == 1)
        || choice.source_player != TriggerPlayer::EventActor
        || choice.chooser != TriggerPlayer::EventActor
        || choice.minimum != 0
        || choice.maximum != 1
        || choice.reveal
        || choice.predicate != TargetPredicate::SourceControllerPermanentTypes(vec![creature])
    {
        return None;
    }
    let resolution = catalog.program(ability.programs.resolution?)?;
    let [
        ..,
        Operation::If {
            else_operations, ..
        },
        Operation::Return,
    ] = resolution.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ConstInt { value: amount, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    (*amount > 0 && *resolution == program(*amount)).then_some(*amount)
}

#[must_use]
pub fn program(amount_value: i64) -> Program {
    let player = Register::new(0, ValueType::Player);
    let chosen = Register::new(1, ValueType::ObjectSet);
    let object = Register::new(3, ValueType::Object);
    let target = Register::new(4, ValueType::Target);
    let counter = Register::new(5, ValueType::Int);
    let counter_amount = Register::new(6, ValueType::Int);
    let damage = Register::new(7, ValueType::Int);
    let size = Register::new(8, ValueType::Int);
    let zero = Register::new(9, ValueType::Int);
    let has_choice = Register::new(10, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, chosen],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CounterChangeProposal,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: size,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![chosen],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: has_choice,
                left: size,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: has_choice,
                then_operations: vec![Operation::ForEach {
                    collection: chosen,
                    item: object,
                    maximum: 1,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ConstInt {
                            out: counter,
                            value: CounterKind::MinusOneMinusOne.runtime_tag(),
                        },
                        Operation::ConstInt {
                            out: counter_amount,
                            value: 1,
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::CounterChange,
                            inputs: vec![target, counter, counter_amount],
                        },
                    ],
                }],
                else_operations: vec![
                    Operation::ConstInt {
                        out: damage,
                        value: amount_value,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![player, damage],
                    },
                ],
            },
            Operation::Return,
        ],
    }
}
