//! "For each opponent, you may put up to one target creature card from that
//! player's graveyard onto the battlefield": the controller keeps or leaves
//! each legal target, and one action then moves all kept ones (rules 608.2d
//! and 608.2e). Each player has at most one of the targets, so a choice of
//! any number of them is one answer for each player.
//!
//! Work: one choice over the targets and one move.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use super::bindings::Scope;
use super::body;
use super::context::{Lowered, Lowering};

/// `None` is another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.loop_player.is_some()
        || !matches!(
            domain,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body: offer,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [ir::Instruction::Effect { operation, result }] = offer.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }),
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Targets(slot) = objects.as_ref() else {
        return None;
    };
    let own = matches!(filter, ir::ObjectFilter::OwnedBy(
        ir::PlayerSet::One(ir::PlayerRef::Bound(player))) if player.0 == binding);
    let group = scope.bindings.group(slot.0)?;
    if !own {
        return None;
    }
    let controller = scope.controller();
    let kept = super::choose::select(scope, controller, group.objects, group.maximum, false);
    let moved = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: result.clone(),
            operation: ir::Operation::Move {
                objects: ir::ObjectSet::Selected(result.clone()),
                destination: destination.clone(),
                qualifiers: qualifiers.clone(),
            },
        }],
    };
    scope
        .selections
        .insert(result.0, (kept, MAXIMUM_BOUNDED_ITEMS));
    Some(lowering.field("body", |lowering| {
        body::lower_program(lowering, scope, &moved)
    }))
}
