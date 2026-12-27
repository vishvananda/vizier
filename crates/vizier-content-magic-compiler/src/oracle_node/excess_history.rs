//! "If that creature was dealt excess damage this turn" and "that excess
//! damage": the excess damage of one object this turn (rule 120.10). The
//! history keeps the sum for each damaged object, and it stays with an object
//! that left (608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, IntegerComparison, Operation, QueryKind, Register, ValueType};

use super::bindings::Scope;
use super::trigger::NodeTrigger;

/// The object whose excess damage `event` counts, when the event names that
/// and nothing else: no source and no other recipient.
pub(super) fn recipient(event: &ir::EventSpec) -> Option<&ir::ObjectRef> {
    let ir::EventSpec::Damage(damage) = event else {
        return None;
    };
    let ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(object)),
        kind: ir::DamageKind::Excess,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    } = damage
    else {
        return None;
    };
    Some(object)
}

/// Whether `filter` says that the candidate was dealt excess damage this turn.
pub(super) fn was_dealt_excess(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::Condition(condition) = filter else {
        return false;
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    matches!(recipient(event), Some(ir::ObjectRef::Candidate))
}

/// Whether the number is the excess damage of the damaged permanent.
pub(super) fn takes(
    event: &ir::EventSpec,
    measure: &ir::HistoryMeasure,
    window: &ir::HistoryWindow,
) -> bool {
    matches!(measure, ir::HistoryMeasure::TotalAmount)
        && matches!(window, ir::HistoryWindow::ThisTurn)
        && matches!(
            recipient(event),
            Some(ir::ObjectRef::Damage(ir::DamageSubject::Recipient))
        )
}

/// Whether the intervening "if" of `ability` asks about the excess damage of
/// the damaged permanent: `None` for another condition. `true` is a trigger
/// whose every watch keeps that permanent.
pub(super) fn asks_damaged(ability: &ir::Ability, trigger: &NodeTrigger) -> Option<bool> {
    let ir::Ability::Triggered {
        intervening_if:
            Some(ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Damage(ir::DamageSubject::Recipient),
                filter,
            }),
        ..
    } = ability
    else {
        return None;
    };
    was_dealt_excess(filter).then(|| {
        std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                matches!(spec.subject, crate::TriggerSubject::MatchingDamage(watch)
                    if watch.stores_damaged())
            })
    })
}

/// "Where X is that excess damage": the amount for the damaged permanent, or
/// `None` where the event of the program names none.
pub(super) fn of_damaged(scope: &mut Scope) -> Option<Register> {
    let object = ir::ObjectRef::Damage(ir::DamageSubject::Recipient);
    let damaged = super::event_subject::retained_permanent(scope, &object)?;
    Some(amount(scope, damaged))
}

/// The excess damage dealt to `object` this turn.
pub(super) fn amount(scope: &mut Scope, object: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ObjectExcessDamageThisTurn,
        inputs: vec![object],
    });
    out
}

/// Whether `object` was dealt excess damage this turn.
pub(super) fn any(scope: &mut Scope, object: Register) -> Register {
    let total = amount(scope, object);
    let zero = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: total,
        right: zero,
        comparison: IntegerComparison::GreaterThan,
    });
    out
}
