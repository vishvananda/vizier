//! "The number of players who ...": one pass over the players of the set
//! that adds one for each member that passes its tests. The tests are the
//! ones that a loop over the same set uses, so a set is counted exactly when
//! it can be acted on.
//!
//! "The number of cards in ... hands" is the same pass, which adds the hand
//! size of each member. A hand size is public (rule 402.3).
//!
//! Work: one visit of each player, times the tests of the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, PlayerFact, QueryKind, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::players;

pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::PlayerSet,
) -> Lowered<Register> {
    let total = scope.emitter.constant(0);
    let one = scope.emitter.constant(1);
    sum(lowering, scope, set, total, |_, _| one)
}

pub(super) fn cards_in_hands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::PlayerSet,
) -> Lowered<Register> {
    let total = scope.emitter.constant(0);
    scope.emitter.require(Capability::StateQuery);
    sum(lowering, scope, set, total, |scope, player| {
        let size = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out: size,
            kind: QueryKind::PlayerHandSize,
            inputs: vec![player],
        });
        size
    })
}

/// The sum of one history fact over the members of the set.
pub(super) fn facts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::PlayerSet,
    fact: PlayerFact,
) -> Lowered<Register> {
    let total = scope.emitter.constant(0);
    sum(lowering, scope, set, total, |scope, player| {
        super::player_facts::read(scope, player, fact)
    })
}

/// Add to `total` the value that `read` gives for each member of the set.
fn sum(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::PlayerSet,
    total: Register,
    read: impl FnOnce(&mut Scope, Register) -> Register,
) -> Lowered<Register> {
    // One snapshot per effect (rule 608.2h). A count inside a loop would be
    // taken again after the effect on an earlier member.
    if scope.loop_player.is_some() || scope.acting_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            set,
            NodeCapability::Slot("nested player count"),
        ));
    }
    let mark = scope.emitter.begin_reading();
    let visited = players::visited_players(lowering, scope, set).map(|visited| {
        // Who did something stays counted after they leave (rule 800.4i).
        let order = players::remembers_the_departed(set).then(|| players::of_the_game(scope));
        players::each_player_with_order(
            scope,
            visited,
            players::Timing::TurnOrder,
            order,
            |scope, player| {
                let value = read(scope, player);
                scope.emitter.push(Operation::CheckedAdd {
                    out: total,
                    left: total,
                    right: value,
                });
            },
        );
    });
    scope.emitter.end_reading(mark);
    visited.map(|()| total)
}
