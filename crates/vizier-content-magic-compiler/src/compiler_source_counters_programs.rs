use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

use crate::CounterKind;

pub(super) fn remove_all_source_counters(counter: CounterKind, kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let current = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![target, counter_kind],
            },
            Operation::CheckedNegate {
                out: amount,
                input: current,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn source_destroy_and_counter_damage(
    counter: CounterKind,
    regeneration_allowed: bool,
    kind: crate::AbilityKind,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let regeneration = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::ConstBool {
                out: regeneration,
                value: regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn source_counter_target_damage(counter: CounterKind, kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn conditional_source_counter(
    counter: CounterKind,
    kind: crate::AbilityKind,
) -> Program {
    let source = Register::new(0, ValueType::Target);
    let participated = Register::new(1, ValueType::Bool);
    let counter_kind = Register::new(2, ValueType::Int);
    let added = Register::new(3, ValueType::Int);
    let removed = Register::new(4, ValueType::Int);
    let controller = Register::new(5, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: participated,
                kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                inputs: vec![source, controller],
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: added,
                value: 1,
            },
            Operation::ConstInt {
                out: removed,
                value: -1,
            },
            Operation::If {
                condition: participated,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![source, counter_kind, added],
                }],
                else_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![source, counter_kind, removed],
                }],
            },
            Operation::Return,
        ],
    }
}

/// A trigger's enchanted event subject must not substitute for its counter source.
pub(super) fn attached_event_source_change(spec: &crate::AbilitySpec) -> Option<Program> {
    let [effect @ crate::EffectSpec::ChangeSourceCounters { .. }] = spec.effects.as_slice() else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered
        && spec.trigger.as_ref()?.subject == crate::TriggerSubject::AttachedObject)
        .then_some(())?;
    let mut program = super::lower_effect(effect, spec.kind)?;
    let target = *program.parameters.first()?;
    (target.value_type == ValueType::Target).then_some(())?;
    let source = Register::new(8, ValueType::Object);
    program.parameters[0] = source;
    program.captures.push(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    program.operations.splice(
        0..0,
        [
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::AsTarget {
                out: target,
                input: source,
            },
        ],
    );
    Some(program)
}

pub(super) fn source_counter_change_program(
    counter: CounterKind,
    constant_amount: Option<i64>,
    maximum: Option<i64>,
    kind: ProgramKind,
) -> Program {
    let source = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let counter_kind = Register::new(2, ValueType::Int);
    let maximum_register = Register::new(3, ValueType::Int);
    let current = Register::new(4, ValueType::Int);
    let remaining = Register::new(5, ValueType::Int);
    let excess = Register::new(6, ValueType::Int);
    let bounded_amount = Register::new(7, ValueType::Int);
    let mut operations = Vec::new();
    let mut parameters = vec![source];
    if let Some(value) = constant_amount {
        operations.push(Operation::ConstInt { out: amount, value });
    } else {
        parameters.push(amount);
    }
    operations.push(Operation::ConstInt {
        out: counter_kind,
        value: counter.runtime_tag(),
    });
    let proposed_amount = if let Some(maximum) = maximum {
        operations.extend([
            Operation::ConstInt {
                out: maximum_register,
                value: maximum,
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::CheckedSubtractFloorZero {
                out: remaining,
                left: maximum_register,
                right: current,
            },
            Operation::CheckedSubtractFloorZero {
                out: excess,
                left: amount,
                right: remaining,
            },
            Operation::CheckedSubtractFloorZero {
                out: bounded_amount,
                left: amount,
                right: excess,
            },
        ]);
        bounded_amount
    } else {
        amount
    };
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: vec![source, counter_kind, proposed_amount],
        },
        Operation::Return,
    ]);
    let mut required_capabilities = BTreeSet::from([Capability::CounterChangeProposal]);
    if maximum.is_some() {
        required_capabilities.insert(Capability::StateQuery);
    }
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}
