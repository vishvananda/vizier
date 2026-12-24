//! Follow the two mutually exclusive top-card movements into their shared result.

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{body, objects};
use oracle_ir_grammar::model::ir;

pub(super) fn branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if let ir::Instruction::If {
        condition: ir::Condition::Outcome(ir::PriorOutcome::FreerunningPaid),
        then,
        otherwise,
    } = instruction
    {
        let result = (|| {
            let invalid = |lowering: &mut Lowering| {
                lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Binding("freerunning top branches"),
                )
            };
            if lowering.freerunning_x_costs != 1
                || scope.resolution != Resolution::Spell
                || !scope.whole_step
                || scope.alternate_top.is_some()
                || scope.bindings.announces()
                || !scope.emitter.body_is_empty()
            {
                return Err(invalid(lowering));
            }
            let mut paid = Scope {
                resolution: Resolution::Spell,
                extent: Extent::Branch,
                alternate_top_branch: true,
                ..Scope::default()
            };
            let mut ordinary = Scope {
                resolution: Resolution::Spell,
                extent: Extent::Branch,
                alternate_top_branch: true,
                ..Scope::default()
            };
            lowering.field("then", |l| body::lower_program(l, &mut paid, then))?;
            lowering.field("otherwise", |l| {
                body::lower_program(l, &mut ordinary, otherwise)
            })?;
            let (
                Some((paid_id, super::bindings::AlternateTopCount::AnnouncedX)),
                Some((ordinary_id, super::bindings::AlternateTopCount::Fixed(count))),
            ) = (paid.alternate_top_move, ordinary.alternate_top_move)
            else {
                return Err(invalid(lowering));
            };
            if paid_id == ordinary_id
                || !paid.emitter.program_is_empty()
                || !ordinary.emitter.program_is_empty()
            {
                return Err(invalid(lowering));
            }
            scope.alternate_top = Some(super::bindings::AlternateTop {
                paid: paid_id,
                ordinary: ordinary_id,
                count,
                joined: None,
            });
            Ok(())
        })();
        return Some(result);
    }
    None
}

pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<()> {
    if scope.alternate_top_move.is_some()
        || !qualifiers.is_empty()
        || !matches!(destination, ir::MovementDestination::Exile { visibility: ir::ExileVisibility::FaceUp, arrival } if arrival.states.is_empty() && arrival.counters.is_empty())
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("alternate top move"),
        ));
    }
    let count = objects::alternate_top_count(objects).ok_or_else(|| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Slot("alternate top count"),
        )
    })?;
    let result = scope
        .result
        .filter(|result| *result != u32::MAX)
        .ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("alternate top receipt"),
            )
        })?;
    scope.alternate_top_move = Some((result, count));
    Ok(())
}

pub(super) fn join(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    results: &[ir::ResultId],
) -> Lowered<()> {
    let fact = scope.alternate_top.as_mut().expect("checked binding");
    let result = scope.result.unwrap_or(u32::MAX);
    if !matches!(results, [a, b] if (a.0 == fact.paid && b.0 == fact.ordinary) || (a.0 == fact.ordinary && b.0 == fact.paid))
        || (result != u32::MAX
            && (fact.joined.is_some() || result == fact.paid || result == fact.ordinary))
        || (result == u32::MAX && fact.joined.is_none())
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("alternate top join"),
        ));
    }
    if result != u32::MAX {
        fact.joined = Some(result);
    }
    Ok(())
}
