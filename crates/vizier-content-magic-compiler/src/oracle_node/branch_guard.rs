//! The tests of an "if" branch: one Boolean, all of several, or one of
//! several. Each operand is evaluated before the branch, once.
//!
//! Work: at most eight tests. One branch repeats once for each test.

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::{condition_leaf, flow, turn_history};

/// The tests of a branch: all of them must hold, or one of them.
pub(super) struct Tests {
    tests: Vec<(Register, bool)>,
    any: bool,
}

/// A condition in a branch slot can use a bounded conjunction or disjunction
/// of boolean operands.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Tests> {
    // What the card keeps of its cast is one test, not two.
    if let Some(value) = super::held_as_cast::read(lowering, scope, condition) {
        return Ok(Tests {
            tests: vec![(value, false)],
            any: false,
        });
    }
    let equivalent = condition_leaf::normalized(condition);
    let condition = equivalent.as_ref().unwrap_or(condition);
    if let Some(holds) = super::object_condition::group_all(lowering, scope, condition) {
        return holds.map(|(value, inverted)| Tests {
            tests: vec![(value, inverted)],
            any: false,
        });
    }
    // The Void ability word has one engine flag for its two histories.
    let (name, parts, any) = if let ir::Condition::AllOf(parts) = condition {
        ("AllOf", parts, false)
    } else if let ir::Condition::AnyOf(parts) = condition
        && !turn_history::void_history(condition)
    {
        ("AnyOf", parts, true)
    } else {
        return flow::lower_condition(lowering, scope, condition).map(|value| Tests {
            tests: vec![(value, false)],
            any: false,
        });
    };
    if parts.is_empty() || parts.len() > 8 {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("bounded combination"),
        ));
    }
    lowering
        .each(name, parts, |lowering, part| {
            let (part, inverted) = flow::polarity(part);
            flow::lower_condition(lowering, scope, part).map(|value| (value, inverted))
        })
        .map(|tests| Tests { tests, any })
}

/// The operations that run `then` where the tests hold and `otherwise` where
/// they do not. Several tests repeat one branch, and every copy of it takes its
/// own continuation slots, so the engine can tell the copies apart.
pub(super) fn branches(
    tests: Tests,
    then: Vec<Operation>,
    otherwise: Vec<Operation>,
    emitter: &mut Emitter,
) -> Vec<Operation> {
    let any = tests.any;
    let (first, repeated) = if any {
        (otherwise, then)
    } else {
        (then, otherwise)
    };
    let count = tests.tests.len();
    let mut repeated = Some(repeated);
    let mut block = first;
    for (position, (test, inverted)) in tests.tests.into_iter().rev().enumerate() {
        // The last use moves the branch and keeps its slots.
        let copy = if position + 1 == count {
            repeated.take()
        } else {
            repeated.clone().map(|mut copy| {
                own_slots(&mut copy, emitter);
                copy
            })
        }
        .unwrap_or_default();
        let (then, otherwise) = if any { (copy, block) } else { (block, copy) };
        block = vec![flow::conditional(test, inverted, then, otherwise)];
    }
    block
}

/// Give every decision of a copied block a new continuation slot.
fn own_slots(operations: &mut [Operation], emitter: &mut Emitter) {
    for operation in operations {
        if let Operation::Choose {
            continuation_slot, ..
        }
        | Operation::ApplyAction {
            continuation_slot: Some(continuation_slot),
            ..
        } = operation
        {
            *continuation_slot = emitter.continuation();
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            own_slots(then_operations, emitter);
            own_slots(else_operations, emitter);
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            own_slots(operations, emitter);
        }
    }
}
