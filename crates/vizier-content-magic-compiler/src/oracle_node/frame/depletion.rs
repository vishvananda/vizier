//! "{T}, Remove a depletion counter: Add {G}{G}. If there are no depletion
//! counters on this land, sacrifice it."
//!
//! A mana program is evaluated once, before its cost is paid (rule 605.3b).
//! The source has no such counter after the cost exactly when it has the
//! removed number before it, so the test reads that number. A removal that is
//! a cost has no replacement.

use std::borrow::Cow;

use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::ir;

use crate::oracle_node::activation::NodeActivation;

/// The body with its test read before the cost, for that shape only.
pub(super) fn before_cost<'a>(cost: &ir::Cost, body: &'a ir::Program) -> Cow<'a, ir::Program> {
    rewritten(cost, body).map_or(Cow::Borrowed(body), Cow::Owned)
}

fn rewritten(cost: &ir::Cost, body: &ir::Program) -> Option<ir::Program> {
    let [
        ir::CostPart::TapSymbol,
        ir::CostPart::RemoveCounters { removals },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(removed),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(count))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let [
        added @ ir::Instruction::Effect {
            operation: ir::Operation::AddMana { .. },
            ..
        },
        ir::Instruction::If {
            condition:
                ir::Condition::ObjectMatches {
                    object: ir::ObjectRef::Source,
                    filter:
                        ir::ObjectFilter::Counters {
                            kind: Some(tested),
                            comparison: ir::Comparison::Equal,
                            value: ir::Expr::Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !same_name(tested, removed) || !otherwise.instructions.is_empty() || *count < 1 {
        return None;
    }
    let mut body = body.clone();
    body.instructions = vec![added.clone(), body.instructions.pop()?];
    let Some(ir::Instruction::If {
        condition:
            ir::Condition::ObjectMatches {
                filter: ir::ObjectFilter::Counters { value, .. },
                ..
            },
        ..
    }) = body.instructions.last_mut()
    else {
        return None;
    };
    *value = ir::Expr::Constant(*count);
    Some(body)
}

/// Whether two counters have one name. A depletion land names its counter.
fn same_name(first: &CounterKind, second: &CounterKind) -> bool {
    matches!(
        (first, second),
        (CounterKind::Named(first), CounterKind::Named(second))
            if std::mem::discriminant(first) == std::mem::discriminant(second)
    )
}

/// Whether the activation is one that the payment can finish: it taps, removes
/// its counters and then sacrifices the source that has none left.
pub(super) fn payable(ability: &ir::Ability, activation: &NodeActivation) -> bool {
    matches!(ability, ir::Ability::Activated { cost, body, .. } if rewritten(cost, body).is_some())
        && activation.mana_cost.is_none()
        && activation.additional_costs.is_empty()
        && activation.source_disposition == crate::ActivationSourceDisposition::None
        && activation.source_counter_cost.is_some()
        && activation.taps_source
}
