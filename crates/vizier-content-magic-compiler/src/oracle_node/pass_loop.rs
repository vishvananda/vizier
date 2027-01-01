//! A player loop that the resolution runs pass by pass, with a decision in a
//! pass. The engine keeps the number of the waiting pass, so a later pass sees
//! what an earlier one did.
//!
//! Rule 101.4 makes the choices of several players in turn order and then does
//! their actions at the same time. Such a loop is not run pass by pass. Only
//! an act that ends before the next player's choice is admitted:
//!
//! - a spell that a player may cast during the resolution is put onto the
//!   stack before the next one (rule 608.2g);
//! - a copy that a player makes or may make, with new targets, is created for
//!   one player after another in turn order (rules 608.2f and 707.10).
//!
//! Every other body keeps its refusal.
//!
//! Work: one pass for each visited player. A rebuild of a wait does not run
//! the finished passes again; it starts at the waiting pass, and the later
//! passes follow.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering};
use super::flow::offered;
use super::play_cards;
use super::players;

/// The act of a body that one player after another does, and that this player
/// may decline.
fn one_at_a_time(
    binding: u32,
    body: &ir::Program,
) -> Option<(Option<&ir::PlayerRef>, &ir::Program)> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    match instruction {
        ir::Instruction::Optional { decider, body }
            if matches!(decider, ir::PlayerRef::Bound(player) if player.0 == binding)
                && matches!(
                    body.instructions.as_slice(),
                    [ir::Instruction::Effect {
                        operation: ir::Operation::PlayCards { .. }
                            | ir::Operation::CopyOnStack { .. },
                        ..
                    }]
                ) =>
        {
            Some((Some(decider), body))
        }
        // "Each other player copies that spell": the copies are made for one
        // player after another, each with that player's new targets.
        ir::Instruction::Effect {
            operation:
                ir::Operation::CopyOnStack {
                    actor: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                    ..
                },
            ..
        } if player.0 == binding => Some((None, body)),
        ir::Instruction::Optional { .. }
        | ir::Instruction::Effect { .. }
        | ir::Instruction::Group(..)
        | ir::Instruction::If { .. }
        | ir::Instruction::Repeatable(..)
        | ir::Instruction::ForEachPlayer { .. }
        | ir::Instruction::ChooseOne { .. }
        | ir::Instruction::RepeatableWithLimit { .. }
        | ir::Instruction::ForEachObject { .. }
        | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        | ir::Instruction::ForEachPlayerInChosenOrder { .. } => None,
    }
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.loop_player.is_some() {
        return None;
    }
    let (decider, act) = one_at_a_time(binding, body)?;
    let visited = match lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    }) {
        Ok(visited) => visited,
        Err(refused) => return Some(Err(refused)),
    };
    let mut lowered = Ok(());
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        // A cast asks its own question; a copy is offered first.
        lowered = match decider {
            Some(decider) => play_cards::lower_optional(lowering, scope, decider, act)
                .unwrap_or_else(|| {
                    lowering.field("body", |lowering| offered(lowering, scope, decider, act))
                }),
            None => lowering.field("body", |lowering| lower_program(lowering, scope, act)),
        };
        scope.loop_player = None;
    });
    Some(lowered)
}
