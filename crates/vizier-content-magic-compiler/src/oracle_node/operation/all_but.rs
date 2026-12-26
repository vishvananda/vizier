//! "Each player sacrifices all of them except N" and "discards the rest of
//! their hand". Each named player keeps the stated number of their own
//! objects, or all when they have fewer (rule 609.3), in turn order (rule
//! 101.4). Then every other object is sacrificed, or discarded, at once
//! (rules 608.2e, 701.9a and 701.21a).
//!
//! Work: one scan of the battlefield or of the hands, one test for each
//! object, and for each answer one pass over the candidates.

use vizier_rules::{
    ActionKind, Capability, ChoosingPlayers, ObjectPredicate, RegionKind, Register, SelectorKind,
    ValueType,
};

use super::super::each_player_choice::{self, CountBound};
use super::super::{bindings::Resolution, filter, movement, objects, players};
use super::{
    Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Operation, Scope, apply, ir,
    sacrifice,
};

/// What the players keep some of.
#[derive(Clone, Copy)]
enum Kept<'a> {
    Permanents(&'a ir::ObjectSet),
    Hand,
}

/// The players, what they choose from and the number each one keeps.
fn read(operation: &ir::Operation) -> Option<(&ir::PlayerSet, Kept<'_>, &ir::Expr)> {
    if let ir::Operation::SacrificeAllBut {
        players,
        objects,
        keep,
    } = operation
    {
        return Some((players, Kept::Permanents(objects), keep));
    }
    if let ir::Operation::DiscardAllBut { players, keep } = operation {
        return Some((players, Kept::Hand, keep));
    }
    None
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let Some((players, kept, keep)) = read(operation) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("objects that players keep"),
        ));
    };
    keep_and_remove(lowering, scope, operation, players, kept, keep)
}

/// A loop over players whose visit is one of these instructions for the
/// visited player is the same instruction for all of them at once (rule
/// 608.2e). `None` is another loop.
pub(in crate::oracle_node) fn each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [ir::Instruction::Effect { operation, result }] = body.instructions.as_slice() else {
        return None;
    };
    let (ir::PlayerSet::One(ir::PlayerRef::Bound(visited)), kept, keep) = read(operation)? else {
        return None;
    };
    (visited.0 == binding).then(|| {
        let mark = scope.emitter.mark();
        keep_and_remove(lowering, scope, operation, domain, kept, keep)?;
        // A later "discarded this way" counts the cards of all players.
        super::super::performed::note(scope, result.0, operation, mark);
        Ok(())
    })
}

fn keep_and_remove(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    kept: Kept<'_>,
    keep: &ir::Expr,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    // A recipient rebuilds the choice from the program of the ability or of
    // the mode that waits.
    if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        return Err(refuse(lowering, "modal object choice"));
    }
    if scope.optional_resolution || scope.payment.is_some() || scope.loop_player.is_some() {
        return Err(refuse(lowering, "object choice within a sequence"));
    }
    if each_player_choice::holds_joint_choice(scope) {
        return Err(refuse(lowering, "second joint choice"));
    }
    // One player is asked alone, about that player's objects. A named group is
    // asked in turn order.
    let (chooser, group, single) = if let ir::PlayerSet::One(player) = players {
        let player = lowering.field("players", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        (player, ChoosingPlayers::All, Some(player))
    } else if let Some(group) = each_player_choice::choosing_players(players) {
        (scope.controller(), group, None)
    } else {
        return Err(refuse(
            lowering,
            "choice by a set of players that no group names",
        ));
    };
    let (candidates, hands) = match kept {
        Kept::Permanents(printed) => (
            permanents(lowering, scope, printed, (group, single))?,
            false,
        ),
        Kept::Hand => (held_cards(scope, single), true),
    };
    let keep = CountBound::Expr(keep);
    let bounds = lowering.field("keep", |lowering| {
        each_player_choice::bound_operands(lowering, scope, keep, keep)
    })?;
    let (_, others) = each_player_choice::select_by_players_bounded(
        scope, chooser, group, candidates, hands, bounds,
    );
    if hands {
        each_player_choice::discard_each(scope, others, MAXIMUM_BOUNDED_ITEMS);
    } else {
        apply(
            scope,
            ActionKind::BatchSacrifice,
            vec![others],
            MAXIMUM_BOUNDED_ITEMS,
        );
    }
    Ok(())
}

/// The permanents that the instruction names and that the choosing players
/// control (rule 701.21a).
fn permanents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
    (group, single): (ChoosingPlayers, Option<Register>),
) -> Lowered<Register> {
    let (matching, maximum) = sacrifice::sacrificed_set(lowering, scope, printed)?;
    let (predicate, player) = if let Some(player) = single {
        (ObjectPredicate::ControlledBy(0), player)
    } else {
        match group {
            ChoosingPlayers::All => return Ok(matching),
            ChoosingPlayers::Opponents => (
                ObjectPredicate::ControlledByOpponentOf(0),
                scope.controller(),
            ),
            ChoosingPlayers::Others | ChoosingPlayers::Owners | ChoosingPlayers::Arranger => {
                return Err(lowering.refuse(
                    "ObjectSet",
                    printed,
                    NodeCapability::Engine("permanents of each other player"),
                ));
            }
        }
    };
    let controlled = filter::Filter {
        predicate: Some(predicate),
        inputs: vec![filter::Input::Register(player)],
        zone: None,
    };
    objects::select_matching(lowering, scope, matching, maximum, controlled)
}

/// The cards in the hand of one player, or in the hands of all players. Only
/// the hands of the players who choose are read.
fn held_cards(scope: &mut Scope, single: Option<Register>) -> Register {
    let (selector, input) = if let Some(player) = single {
        (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Hand, Some(player)),
        )
    } else {
        (
            SelectorKind::ObjectsInHandsOfPlayers,
            players::turn_order(scope),
        )
    };
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector,
        inputs: vec![input],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}
