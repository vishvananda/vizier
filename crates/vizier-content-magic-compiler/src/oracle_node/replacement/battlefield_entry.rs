//! Battlefield-active replacements of an entering event.

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{NodeAbility, NodeStatic, continuous, filter, mechanic_cast, rule_change};

/// The same rule as a spell or ability creates it for this turn (rules
/// 611.2a and 614.1c).
pub(super) fn this_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (objects, body): (&ir::ObjectFilter, &ir::Program),
) -> Lowered<()> {
    let ir::Operation::CreateReplacement {
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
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
    continuous::entry_rule_this_turn(lowering, scope, operation, &rule.program)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if let Some(rule) = super::count::entry(lowering, objects, body) {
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
