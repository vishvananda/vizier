//! Battlefield-active replacements of an entering event.

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{NodeAbility, NodeStatic, continuous, filter, mechanic_cast, rule_change};
use crate::gather::Gather as _;

/// The same rule as a spell or ability creates it for this turn or until
/// its controller's next turn (rules 611.2a and 614.1c).
pub(super) fn this_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (objects, body): (&ir::ObjectFilter, &ir::Program),
) -> Lowered<()> {
    if let ir::Operation::CreateReplacement {
        limit: ir::ReplacementLimit::NextOccurrence,
        duration: ir::Duration::EndOfTurn,
        ..
    } = operation
    {
        return super::count::next_entry(lowering, scope, operation, objects, body);
    }
    let ir::Operation::CreateReplacement {
        limit: ir::ReplacementLimit::UntilExpired,
        duration:
            duration @ (ir::Duration::EndOfTurn
            | ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)),
        ..
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no entry rule but one for this turn"),
        ));
    };
    let NodeAbility::Static(rule) = lower(lowering, objects, body)? else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no entry rule but a restriction"),
        ));
    };
    continuous::entry_rule_this_turn(lowering, scope, operation, &rule.program, duration)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if let Some(rule) = super::count::entry(lowering, objects, body) {
        return rule;
    }
    if let Some(rule) = uncast_exiled(lowering, objects, body) {
        return rule;
    }
    // A filter that the closed restrictions do not hold is a prohibition
    // over the shared predicate.
    let tap_state = if let [instruction] = body.instructions.as_slice()
        && let Some(ir::EventChange::SetTapped(tapped)) = super::modification(instruction)
    {
        Some(*tapped)
    } else {
        None
    };
    if tap_state == Some(false) {
        let program = lowering.field("event", |lowering| {
            lowering.field("objects", |lowering| {
                rule_change::described_entry_state(lowering, objects, true)
            })
        });
        return Ok(entry_rule(program?));
    }
    let taps = tap_state == Some(true);
    let closed = lowering.trial(|lowering| filter::entry_restriction(lowering, objects));
    let predicate = if let Some(closed) = closed {
        Ok(closed)
    } else {
        let program = lowering.field("event", |lowering| {
            lowering.field("objects", |lowering| {
                rule_change::described_entry_state(lowering, objects, false)
            })
        });
        if taps {
            return Ok(entry_rule(program?));
        }
        // A change that is not tapping keeps its own refusal below.
        program.map(|_| (None, false))
    };
    let change = lowering.field("body", |lowering| {
        if let [instruction] = body.instructions.as_slice()
            && matches!(
                super::modification(instruction),
                Some(ir::EventChange::SetTapped(true))
            )
        {
            Ok(())
        } else {
            Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no change to another permanent's entry but tapping"),
            ))
        }
    });
    let (mask, opponents) = predicate?;
    change?;
    let (kind, values) = match (mask, opponents) {
        (None, false) => (RestrictionKind::PermanentsEnterTapped, Vec::new()),
        (Some(mask), false) => (
            RestrictionKind::PermanentTypesEnterTapped,
            vec![i64::from(mask)],
        ),
        (Some(mask), true) => (
            RestrictionKind::OpponentsPermanentTypesEnterTapped,
            vec![i64::from(mask)],
        ),
        (None, true) => unreachable!("an opponent predicate requires a type mask"),
    };
    Ok(entry_rule(mechanic_cast::restriction(kind, &values)))
}

/// "If a creature would enter and it wasn't cast, exile it instead" (rules
/// 614.1a and 614.12). The entry act states that the permanent was not cast;
/// the other parts of the filter describe it. A token that would enter is not
/// a move, which the engine does not replace, so the filter must leave tokens
/// out. `None` is another replacement.
fn uncast_exiled(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    let Some(ir::EventChange::SetDestination(ir::Destination::Exile)) =
        super::modification(instruction)
    else {
        return None;
    };
    let ir::ObjectFilter::AllOf(parts) = objects else {
        return None;
    };
    let uncast = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner) if matches!(
            inner.as_ref(),
            ir::ObjectFilter::Cast {
                by: None,
                from: None
            }
        ))
    };
    if !parts.iter().any(uncast) {
        return None;
    }
    let nontoken = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::Token))
    };
    if !parts.iter().any(nontoken) {
        return Some(Err(lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine("no exile of an uncast token that would be created"),
        )));
    }
    let mut rest: Vec<ir::ObjectFilter> =
        parts.iter().filter(|part| !uncast(part)).cloned().gather();
    // The nontoken part stays, so the list is not empty.
    let described = if rest.len() == 1 {
        rest.remove(0)
    } else {
        ir::ObjectFilter::AllOf(rest)
    };
    Some(
        lowering
            .field("event", |lowering| {
                lowering.field("objects", |lowering| {
                    rule_change::entry_program(
                        lowering,
                        objects,
                        &described,
                        vizier_rules::ProhibitedAct::EntersUncastExiled,
                    )
                })
            })
            .map(entry_rule),
    )
}

fn entry_rule(program: vizier_rules::Program) -> NodeAbility {
    NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}
