//! "Remove any number of counters", "remove X counters", "move any number of
//! counters": as the instruction resolves, the controller names a number for
//! each counter kind of each permanent (rules 122.5 and 608.2d). The least
//! and the most of all numbers together come from the printed count. A later
//! "removed this way" reads how many counters the permanents lost.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ObjectMeasure, ObjectReduction};

use super::{
    ActionKind, Capability, Lowered, Lowering, NodeCapability, Operation, Register, Scope,
    ValueType, apply, ir, objects,
};

/// The permanents whose counters the choice can take.
pub(super) fn holders(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
) -> Lowered<Register> {
    if let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
        recipients
    {
        let target =
            super::remove_counters::permanent_target(lowering, scope, operation, slot.0, *index)?;
        let object = super::super::object_refs::object_of(scope, target);
        let set = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::AsObjectSet {
            out: set,
            input: object,
        });
        return Ok(set);
    }
    let ir::Recipients::Objects(found) = recipients else {
        return Err(refusal(lowering, operation));
    };
    if matches!(found, ir::ObjectSet::One(_)) {
        return Err(refusal(lowering, operation));
    }
    match lowering.field("recipients", |lowering| {
        objects::lower_objects(lowering, scope, found)
    })? {
        objects::Objects::Set(set, _) => Ok(set),
        objects::Objects::One(_) => Err(refusal(lowering, operation)),
    }
}

fn refusal(lowering: &mut Lowering, operation: &ir::Operation) -> super::super::context::Refused {
    lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("choosing counters of these recipients"),
    )
}

/// The least and the most counters of one printed count. `None` is a count
/// that this choice does not read.
pub(super) fn bounds(
    lowering: &mut Lowering,
    scope: &mut Scope,
    count: &ir::Count,
) -> Option<Lowered<(Register, Register)>> {
    let number = |lowering: &mut Lowering, scope: &mut Scope, expr: &ir::Expr| {
        lowering.field("amount", |lowering| {
            super::super::values::nonnegative(lowering, scope, expr)
        })
    };
    match count {
        ir::Count::Exactly(expr) => {
            Some(number(lowering, scope, expr).map(|number| (number, number)))
        }
        ir::Count::UpTo(expr) => {
            Some(number(lowering, scope, expr).map(|number| (scope.emitter.constant(0), number)))
        }
        ir::Count::AnyNumber => Some(Ok((
            scope.emitter.constant(0),
            scope.emitter.constant(i64::from(u32::MAX)),
        ))),
        ir::Count::All
        | ir::Count::AtLeast(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. } => None,
    }
}

pub(super) fn remove(scope: &mut Scope, holders: Register, (least, most): (Register, Register)) {
    with_removal_receipt(scope, holders, |scope| {
        let controller = scope.controller();
        apply(
            scope,
            ActionKind::RemoveChosenCounters,
            vec![controller, holders, least, most],
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        );
    });
}

/// Measure the actual counters removed by one operation from these holders.
pub(super) fn with_removal_receipt(
    scope: &mut Scope,
    holders: Register,
    remove: impl FnOnce(&mut Scope),
) {
    let read = scope.result.filter(|result| *result != u32::MAX);
    let before = read.map(|_| counters_on(scope, holders));
    remove(scope);
    if let Some((result, before)) = read.zip(before) {
        let after = counters_on(scope, holders);
        let removed = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: removed,
            left: before,
            right: after,
        });
        scope.counts_after_change = true;
        scope.removal = Some(super::super::bindings::CounterRemoval {
            result,
            // No counter event names the number, so it is read here.
            delta: removed,
            receipt: Some(removed),
        });
    }
}

pub(super) fn move_to(
    scope: &mut Scope,
    holders: Register,
    destination: Register,
    (least, most): (Register, Register),
) {
    let controller = scope.controller();
    apply(
        scope,
        ActionKind::MoveChosenCounters,
        vec![controller, holders, destination, least, most],
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
}

/// All counters that the permanents of a set have.
fn counters_on(scope: &mut Scope, objects: Register) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::AggregateObjects {
        out,
        objects,
        measure: ObjectMeasure::Counters(None),
        reduction: ObjectReduction::Sum,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    out
}
