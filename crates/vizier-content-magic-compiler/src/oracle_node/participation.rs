//! Who performed an earlier instruction of several players, for a later
//! instruction that asks (rules 608.2c and 608.2e). The loop owner records the
//! players, or the objects that they chose, at each instruction of a visit.
//! "Each player who did" reads that record for the member that it tests.
//!
//! Work: one pass over the recorded set for each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::{players, receipt};

/// Who reached an instruction of a player loop, by result number.
#[derive(Debug, Default)]
pub(super) struct Receipts {
    done: BTreeMap<u32, Participants>,
    /// The gathered players of each offer that ended with their own shuffle.
    shuffled: Vec<u16>,
}

#[derive(Debug, Clone, Copy)]
enum Participants {
    /// The players who accepted the offer.
    Players(Register),
    /// The cards that the players chose from their own hands to act on.
    Owners(Register),
    /// The players that the program gathered under a capture tag.
    Gathered(u16),
}

impl Receipts {
    pub(super) fn players(&mut self, instruction: &ir::Instruction, players: Register) {
        self.record(instruction, Participants::Players(players));
    }

    pub(super) fn owners(&mut self, instruction: &ir::Instruction, cards: Register) {
        self.record(instruction, Participants::Owners(cards));
    }

    /// The players under `set` are those who did the instruction `result`.
    pub(super) fn gathered(&mut self, result: u32, set: u16) {
        self.done.insert(result, Participants::Gathered(set));
    }

    /// The players under `set` are those who accepted an offer whose last
    /// instruction shuffles the library of the visited player.
    pub(super) fn shuffled(&mut self, last: &ir::Instruction, visited: u32, set: u16) {
        if let ir::Instruction::Effect {
            operation:
                ir::Operation::Shuffle {
                    players: ir::PlayerSet::One(ir::PlayerRef::Bound(shuffler)),
                    ..
                },
            ..
        } = last
            && shuffler.0 == visited
        {
            self.shuffled.push(set);
        }
    }

    fn record(&mut self, instruction: &ir::Instruction, participants: Participants) {
        if let ir::Instruction::Effect { result, .. } = instruction
            && result.0 != u32::MAX
        {
            self.done.insert(result.0, participants);
        }
    }
}

/// The player and the instruction of a test that the player did it: "who did",
/// or "who discarded a card this way", which counts the cards that the player
/// moved.
pub(super) fn who_did(condition: &ir::Condition) -> Option<(&ir::PlayerRef, u32)> {
    if let ir::Condition::PlayerTook { player, result }
    | ir::Condition::PlayerPaymentChosen { player, result } = condition
    {
        return Some((player, result.0));
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    // "At least one" and "more than none" are the same test.
    if !matches!(
        (comparison, value),
        (ir::Comparison::GreaterOrEqual, 1) | (ir::Comparison::Greater, 0)
    ) {
        return None;
    }
    let ir::ObjectSet::MovedBy { result, player, .. } = objects.as_ref() else {
        return None;
    };
    Some((player, result.0))
}

/// Whether the player is one of those who did the named instruction. `None`
/// is a condition without such a record.
pub(super) fn condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    // "Each player who shuffled this way" names the one earlier offer that
    // ends with a shuffle (rule 608.2c). With two, the words name neither.
    let shuffled = if let ir::Condition::PlayerState {
        player,
        state: ir::PlayerState::ShuffledThisWay,
    } = condition
    {
        let [set] = scope.participation.shuffled[..] else {
            return None;
        };
        Some((player, None, Participants::Gathered(set)))
    } else {
        None
    };
    let (player, result, participants) = match shuffled {
        Some(read) => read,
        None => {
            let (player, result) = who_did(condition)?;
            let participants = *scope.participation.done.get(&result)?;
            (player, Some(result), participants)
        }
    };
    // A gathered player set can answer who could act, but cannot identify
    // the permanent that player actually sacrificed. Let the receipt owner
    // count and bind the same pre-move objects for this guard (rule 608.2h).
    if scope
        .sacrifice_share
        .is_some_and(|share| result == Some(share.result) && share.members.is_none())
    {
        return None;
    }
    Some(
        lowering
            .field("player", |lowering| {
                players::lower_player(lowering, scope, player)
            })
            .map(|member| read(scope, participants, member)),
    )
}

fn read(scope: &mut Scope, participants: Participants, member: Register) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    match participants {
        Participants::Players(players) => member_of(scope, out, member, players),
        Participants::Gathered(tag) => {
            let players = receipt::load(scope, tag, ValueType::PlayerSet);
            member_of(scope, out, member, players);
        }
        Participants::Owners(cards) => {
            let owned = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: owned,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![cards, member],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            let count = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![owned],
            });
            let one = scope.emitter.constant(1);
            scope.emitter.push(Operation::CompareInt {
                out,
                left: count,
                right: one,
                comparison: IntegerComparison::GreaterThanOrEqual,
            });
        }
    }
    out
}

fn member_of(scope: &mut Scope, out: Register, member: Register, players: Register) {
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerInSet,
        inputs: vec![member, players],
    });
}
