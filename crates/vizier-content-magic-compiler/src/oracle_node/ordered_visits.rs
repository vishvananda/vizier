//! A player loop that runs one whole visit after another, in turn order. Rule
//! 608.2f processes actions on several players one at a time when they can
//! not be one action, and rule 121.2c orders the draws of several players the
//! same way. The engine keeps the waiting visit, so a visit can ask a
//! question. Work: one visit for each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::{scan, villainous_loop};

/// The lowering of a loop whose visits are ordered. The result is `None` for
/// every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if !(takes_a_shared_card(body)
        || draws_up_to(body, binding)
        || counts_on_own_new_token(body, binding)
        || walks_then_moves_own_library(body, binding))
    {
        return None;
    }
    // A move of a visit can report its arrival to that visit.
    let named = scope.batch_moves.keys().copied().collect::<BTreeSet<_>>();
    let walk = walks_then_moves_own_library(body, binding);
    // Test the real prefix before entering the loop. The open visit itself
    // makes `repeats` true, but does not invalidate this proof. The engine
    // cursor commits each visit before a later visit reads its library.
    let proof = walk.then(|| (binding, scan::order_committed(scope, false)));
    let outer_walk = std::mem::replace(&mut scope.ordered_reveal_walk, proof);
    let lowered =
        villainous_loop::visits(lowering, scope, instruction, domain, binding, body, true);
    scope.ordered_reveal_walk = outer_walk;
    scope.batch_moves.retain(|result, _| named.contains(result));
    Some(lowered)
}

/// The controller mills a card of their own in each visit, so each visit takes
/// the card that the visit before it left on top (rule 608.2f).
fn takes_a_shared_card(body: &ir::Program) -> bool {
    body.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Mill {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    ..
                },
                ..
            }
        )
    })
}

/// The visited player draws as many cards as they choose (rule 121.2c).
fn draws_up_to(body: &ir::Program, binding: u32) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::DrawUpTo {
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                ..
            },
            ..
        }] if player.0 == binding
    )
}

/// The visited player creates tokens, and counters go on those. Nobody
/// chooses between the visits, so no player sees one creation without the
/// others, and each visit reads the number of its own player.
fn counts_on_own_new_token(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            result: created,
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                    ..
                },
        },
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    player.0 == binding
        && matches!(placements.as_slice(), [placement]
            if matches!(&placement.recipients,
                ir::Recipients::Objects(ir::ObjectSet::Created(set)) if set.0 == created.0))
}

/// A visit reveals a prefix of that player's library and moves precisely that
/// observed set to its owners' graveyards, before the next visit starts.
fn walks_then_moves_own_library(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            result: observed,
            operation:
                ir::Operation::RevealUntil {
                    library: ir::PlayerRef::Bound(player),
                    count: ir::Expr::Constant(1),
                    at_most: None,
                    ..
                },
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects:
                        ir::ObjectSet::InZone {
                            objects,
                            zone: ir::EventZone::Library,
                        },
                    destination: ir::MovementDestination::OwnersGraveyard(arrival),
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    player.0 == binding
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(objects.as_ref(), ir::ObjectSet::Observed(result) if result.0 == observed.0)
}

#[cfg(test)]
#[path = "ordered_visits_tests.rs"]
mod tests;
