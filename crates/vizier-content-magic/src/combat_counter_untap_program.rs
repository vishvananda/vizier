//! A noted combat group receives its counters before tapping and restrictions.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, ObjectRelationKind, Operation, Program,
    ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

use crate::CounterKind;

#[must_use]
pub fn combat_counter_untap_program(kind: CounterKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let relation = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let counter = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    let tapped = Register::new(6, ValueType::Bool);
    let duration = Register::new(7, ValueType::Duration);
    let target = Register::new(9, ValueType::Target);

    let for_each = |actions: Vec<Operation>| {
        let item = Register::new(8, ValueType::Object);
        let mut operations = vec![Operation::AsTarget {
            out: target,
            input: item,
        }];
        operations.extend(actions);
        Operation::ForEach {
            collection: objects,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }
    };
    let apply = |kind, inputs| Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    };
    let capture_target = Operation::Capture {
        capture_tag: 0,
        value: target,
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: ObjectRelationKind::CombatOpponent.runtime_tag(),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: counter,
                value: kind.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![for_each(vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![target, counter, amount],
                }])],
            },
            for_each(vec![apply(
                ActionKind::SetObjectTapped,
                vec![target, tapped],
            )]),
            for_each(vec![
                capture_target.clone(),
                Operation::Capture {
                    capture_tag: 1,
                    value: counter,
                },
                apply(ActionKind::CreateReplacementEffect, vec![ability, duration]),
            ]),
            for_each(vec![
                capture_target,
                apply(ActionKind::CreateContinuousEffect, vec![ability, duration]),
            ]),
            Operation::Return,
        ],
    }
}

pub(crate) fn counter_kind(program: &Program) -> Option<CounterKind> {
    let [
        _,
        Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            ..
        },
        Operation::ConstInt { value, .. },
        _,
        _,
        _,
        Operation::Simultaneous { .. },
        ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let kind = CounterKind::from_runtime_tag(*value)?;
    (*program == combat_counter_untap_program(kind)).then_some(kind)
}
