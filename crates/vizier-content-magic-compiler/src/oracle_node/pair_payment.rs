//! A payment with one object of each of two sets ("exile a Human you control
//! and an artifact you control"). The two are different objects and move as
//! one event (CR 118.3, 608.2d). Work: one read of each set.
use vizier_rules::{IntegerFunction, ObjectPredicate};

use super::{
    Act, ActionKind, Capability, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, Operation, Register,
    Scope, SelectorKind, ValueType, act_on, at_least, branch_on, compare_at_least, select, size_of,
};

/// Whether each set has a member and the two have two members together.
pub(super) fn pair_offered(scope: &mut Scope, first: Register, second: Register) -> Register {
    let either = union(scope, first, second);
    let none = scope.emitter.constant(0);
    let mut members = size_of(scope, either);
    for set in [first, second] {
        let one = scope.emitter.constant(1);
        let some = at_least(scope, set, one);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::IntegerFunction {
            out,
            function: IntegerFunction::Choose,
            inputs: vec![some, members, none],
        });
        members = out;
    }
    let two = scope.emitter.constant(2);
    compare_at_least(scope, members, two)
}

fn union(scope: &mut Scope, first: Register, second: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![first, second],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The members of `set` that `excluded` does not hold.
fn without(scope: &mut Scope, set: Register, excluded: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects: set,
        predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
        inputs: vec![excluded],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The payer names one object of each set, one choice after the other, and
/// the two are taken as one event. An only member of the second set is not
/// offered for the first choice, so that the second one stays possible (rule
/// 118.3). No later instruction names what a pair took.
pub(super) fn take_pair(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    receipt: u32,
    (first, second): (Register, Register),
    act: Act<'_>,
) -> Lowered<()> {
    let two = scope.emitter.constant(2);
    let several = at_least(scope, second, two);
    let open = without(scope, first, second);
    let take = |lowering: &mut Lowering, scope: &mut Scope, first: Register| -> Lowered<()> {
        let one = scope.emitter.constant(1);
        let chosen = select(scope, player, first, one);
        let rest = without(scope, second, chosen);
        let other = select(scope, player, rest, one);
        let both = union(scope, chosen, other);
        act_on(lowering, scope, player, (receipt, None), act, both, Some(2))?;
        Ok(())
    };
    branch_on(
        lowering,
        scope,
        several,
        |lowering, scope| take(lowering, scope, first),
        |lowering, scope| take(lowering, scope, open),
    )
}
