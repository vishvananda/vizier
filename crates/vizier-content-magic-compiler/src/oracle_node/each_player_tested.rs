//! "Each player chooses any number of creatures they control with total
//! power 4 or less" and "each player chooses a party": one choice of each
//! player whose whole answer meets a condition (rule 608.2d). The engine
//! tests the answer; nothing lists the subsets.
//!
//! Work: one selection for each group of the condition, of which a party has
//! four.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectNumber, Register, SelectionSetTest};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects;

/// The condition as the instruction prints it.
pub(super) enum Condition<'a> {
    /// The total power of the chosen creatures is at most this number.
    TotalPower(i64),
    /// Up to one creature for each of these descriptions, each creature for
    /// one of them.
    OneForEach(&'a [ir::ObjectFilter]),
}

/// `None` is a choice without such a condition, or with another one.
pub(super) fn condition<'a>(
    count: &ir::Count,
    constraints: &'a [ir::SelectionConstraint],
) -> Option<Condition<'a>> {
    let [constraint] = constraints else {
        return None;
    };
    if let ir::SelectionConstraint::TotalProperty {
        property: ir::Property::Power,
        comparison: ir::Comparison::LessOrEqual,
        amount: ir::Expr::Constant(total),
    } = constraint
    {
        return matches!(count, ir::Count::AnyNumber)
            .then(|| Condition::TotalPower(i64::from(*total)));
    }
    let ir::SelectionConstraint::OneForEach(kinds) = constraint else {
        return None;
    };
    let every = matches!(count, ir::Count::UpTo(ir::Expr::Constant(most))
        if usize::try_from(*most).is_ok_and(|most| most == kinds.len()));
    let described = kinds.iter().all(|kind| {
        matches!(
            kind,
            ir::ObjectFilter::Subtype(_) | ir::ObjectFilter::CardType(_)
        )
    });
    (every && described && !kinds.is_empty()).then_some(Condition::OneForEach(kinds))
}

/// The further operands of the choice: the code of the test, its number and
/// its groups. A group is every permanent of its description; an answer holds
/// only candidates of its player.
pub(super) fn operands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &Condition<'_>,
) -> Lowered<Vec<Register>> {
    let (test, bound, kinds) = match condition {
        Condition::TotalPower(total) => (
            SelectionSetTest::TotalAtMost(ObjectNumber::Power),
            *total,
            &[][..],
        ),
        Condition::OneForEach(kinds) => (SelectionSetTest::OneForEach, 0, *kinds),
    };
    let mut operands = vec![
        scope.emitter.constant(test.code()),
        scope.emitter.constant(bound),
    ];
    for kind in kinds {
        let group = ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: kind.clone(),
        };
        let lowered = lowering.field("constraints", |lowering| {
            objects::lower_objects(lowering, scope, &group)
        })?;
        let objects::Objects::Set(set, _) = lowered else {
            return Err(lowering.refuse(
                "ObjectSet",
                &group,
                NodeCapability::Engine("a choice among objects that are no set"),
            ));
        };
        operands.push(set);
    }
    Ok(operands)
}
