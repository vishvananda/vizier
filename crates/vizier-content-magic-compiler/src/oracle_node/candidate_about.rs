//! "If 4 or more damage was dealt to it this turn": a test whose filter is a
//! condition about the candidate. When no predicate atom answers it for a
//! candidate, the condition about the one tested object states the same
//! (rule 608.2c), and the reader of conditions lowers it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The condition that `filter` states about `object`. `None` is a filter that
/// is not a condition, one that a predicate answers, or one whose condition
/// names the candidate in a place that is not rewritten here.
pub(super) fn condition(
    filter: &ir::ObjectFilter,
    object: &ir::ObjectRef,
) -> Option<ir::Condition> {
    if let ir::ObjectFilter::Not(inner) = filter {
        return condition(inner, object).map(|about| ir::Condition::Not(Box::new(about)));
    }
    let ir::ObjectFilter::Condition(stated) = filter else {
        return None;
    };
    if super::filter::a_record_answers(stated) {
        return None;
    }
    about(stated, object)
}

fn about(stated: &ir::Condition, object: &ir::ObjectRef) -> Option<ir::Condition> {
    if let ir::Condition::Not(inner) = stated {
        return about(inner, object).map(|about| ir::Condition::Not(Box::new(about)));
    }
    let ir::Condition::Compare { left, test } = stated else {
        return None;
    };
    Some(ir::Condition::Compare {
        left: number(left, object)?,
        test: test.clone(),
    })
}

fn number(left: &ir::Expr, object: &ir::ObjectRef) -> Option<ir::Expr> {
    if let ir::Expr::EventHistory {
        event,
        measure,
        window,
    } = left
    {
        return Some(ir::Expr::EventHistory {
            event: Box::new(event_of(event, object)?),
            measure: measure.clone(),
            window: window.clone(),
        });
    }
    if let ir::Expr::ManaSpent {
        object: ir::ObjectRef::Candidate,
        filter,
        aggregation,
    } = left
    {
        return Some(ir::Expr::ManaSpent {
            object: object.clone(),
            filter: filter.clone(),
            aggregation: aggregation.clone(),
        });
    }
    None
}

/// The event with `object` where it names the candidate.
fn event_of(event: &ir::EventSpec, object: &ir::ObjectRef) -> Option<ir::EventSpec> {
    let named = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate)
        )
    };
    let tested = || ir::ObjectFilter::SameObject(object.clone());
    if let ir::EventSpec::Damage(damage) = event {
        let mut damage = damage.clone();
        if named(&damage.sources) {
            damage.sources = tested();
            return Some(ir::EventSpec::Damage(damage));
        }
        if let ir::DamageRecipients::Objects(recipients) = &damage.recipients
            && named(recipients)
        {
            damage.recipients = ir::DamageRecipients::Objects(tested());
            return Some(ir::EventSpec::Damage(damage));
        }
    }
    None
}
