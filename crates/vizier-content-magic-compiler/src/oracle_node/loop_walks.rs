//! "Each player reveals cards from the top of their library until they reveal
//! ...": one walk in each library, and then what the players do with the
//! revealed cards.
//!
//! Every player performs the first instruction, and then they perform the next
//! one (rules 101.4 and 608.2e). So the cards of all walks are one public set,
//! and a move takes each player's part of it at the same time. A step that
//! orders or shuffles a library touches that library alone, so it runs for one
//! player after another.
//!
//! Work: one walk of each library, and one pass over the revealed cards for
//! each later step.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE, Operation, Register, ValueType,
};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{card_sets, joint_step, players, receipt, reveal_until, scan};

/// The loop, when its visits start with a walk of the visited player's own
/// library. `None` is another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, binding): (&ir::PlayerSet, u32),
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            result,
            operation: walk @ ir::Operation::RevealUntil { library, .. },
        },
        steps @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if scope.loop_player.is_some() || !is_visited(library, binding) {
        return None;
    }
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap))
    };
    // The joint move of the cards puts the program on the cursor, which commits
    // each earlier instruction before the walks (rule 608.2c).
    let moves = !steps.iter().all(|step| own_library_step(step, binding));
    if !(scan::orders_known(scope) || moves && scan::order_committed(scope, false)) {
        let gap = "zone order after an earlier instruction of the program";
        return Some(Err(refuse(lowering, gap)));
    }
    Some((|| {
        let (Some(cards), Some(walkers)) = (
            receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet),
            receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet),
        ) else {
            return Err(refuse(lowering, receipt::GATHERED_SETS_SPENT));
        };
        let visited = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, domain)
        })?;
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            scope.loop_player = Some((binding, item));
            let walked =
                lowering.field("body", |lowering| reveal_until::walk(lowering, scope, walk));
            scope.loop_player = None;
            for (capture_tag, value) in [(cards, walked?.revealed), (walkers, item)] {
                scope
                    .emitter
                    .push(Operation::Capture { capture_tag, value });
            }
            Ok(())
        })?;
        let revealed = receipt::load(scope, cards, ValueType::ObjectSet);
        card_sets::revealed_in_libraries(scope, result.0, revealed);
        for step in steps {
            // The set of the players is not read again after a change.
            if own_library_step(step, binding) {
                let walkers = receipt::load(scope, walkers, ValueType::PlayerSet);
                one_after_another(lowering, scope, (walkers, binding), step)?;
                continue;
            }
            let moved = joint_step::after_walk(lowering, scope, (domain, binding), result.0, step);
            let Some(moved) = moved else {
                let gap = "step of this kind after a walk of each library";
                return Err(refuse(lowering, gap));
            };
            moved?;
        }
        Ok(())
    })())
}

fn is_visited(player: &ir::PlayerRef, binding: u32) -> bool {
    matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding)
}

/// A step that changes only the order of the visited player's own library and
/// asks nothing.
fn own_library_step(step: &ir::Instruction, binding: u32) -> bool {
    let ir::Instruction::Effect { operation, .. } = step else {
        return false;
    };
    if let ir::Operation::ReorderLibrary {
        library_owner,
        order: ir::CardOrder::Random | ir::CardOrder::Preserve,
        ..
    } = operation
    {
        return is_visited(library_owner, binding);
    }
    matches!(
        operation,
        ir::Operation::Shuffle {
            players: ir::PlayerSet::One(player),
            excluding: None,
        } if is_visited(player, binding)
    )
}

/// The step for each of these players.
fn one_after_another(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (walkers, binding): (Register, u32),
    step: &ir::Instruction,
) -> Lowered<()> {
    let program = ir::Program {
        instructions: vec![step.clone()],
    };
    players::each_player_with_order(
        scope,
        players::Visited::gathered(),
        players::Timing::TurnOrder,
        Some(walkers),
        |scope, item| {
            scope.loop_player = Some((binding, item));
            let lowered =
                lowering.field("body", |lowering| lower_program(lowering, scope, &program));
            scope.loop_player = None;
            lowered
        },
    )
}

#[cfg(test)]
#[path = "loop_walks_tests.rs"]
mod tests;
