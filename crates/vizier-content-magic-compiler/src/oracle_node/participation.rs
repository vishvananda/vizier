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
pub(super) struct Receipts(BTreeMap<u32, Participants>);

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
        self.0.insert(result, Participants::Gathered(set));
    }

    fn record(&mut self, instruction: &ir::Instruction, participants: Participants) {
        if let ir::Instruction::Effect { result, .. } = instruction
            && result.0 != u32::MAX
        {
            self.0.insert(result.0, participants);
        }
    }
}

/// The result that the shuffle of each player's offer takes here. The words
/// give it none.
const SHUFFLE_RECORD: u32 = u32::MAX - 100;

/// "Each player may shuffle ... Each player who does draws": the players who
/// shuffled are those who accepted the offer that holds the shuffle, so the
/// test is "who did" of that instruction (rule 608.2c). `None` is another
/// program.
pub(super) fn shuffled_record(program: &ir::Program) -> Option<ir::Program> {
    let [
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            binding: visited,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players:
                        ir::PlayerSet::Matching {
                            binding: tested,
                            condition,
                        },
                    amount,
                },
            result: drawn,
        },
        rest @ ..,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let ir::Condition::PlayerState {
        player: ir::PlayerRef::Bound(subject),
        state: ir::PlayerState::ShuffledThisWay,
    } = condition.as_ref()
    else {
        return None;
    };
    let offer = offered_shuffle(body, visited.0)?;
    if subject.0 != tested.0 {
        return None;
    }
    let mut steps = offer.clone();
    let ir::Instruction::Optional { body: offered, .. } = &mut steps else {
        return None;
    };
    let Some(ir::Instruction::Effect { result, .. }) = offered.instructions.last_mut() else {
        return None;
    };
    result.0 = SHUFFLE_RECORD;
    let mut record = body.clone();
    record.instructions = vec![steps];
    let test = ir::Condition::PlayerTook {
        player: ir::PlayerRef::Bound(subject.clone()),
        result: ir::ResultId(SHUFFLE_RECORD),
    };
    let mut flat = program.clone();
    flat.instructions = vec![
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            binding: visited.clone(),
            starting_with: None,
            in_chosen_direction: false,
            body: record,
        },
        ir::Instruction::Effect {
            operation: ir::Operation::Draw {
                players: ir::PlayerSet::Matching {
                    binding: tested.clone(),
                    condition: Box::new(test),
                },
                amount: amount.clone(),
            },
            result: drawn.clone(),
        },
    ];
    flat.instructions.extend_from_slice(rest);
    Some(flat)
}

/// The sole offer of a visit, which ends with a shuffle by the visited player.
fn offered_shuffle(body: &ir::Program, visited: u32) -> Option<&ir::Instruction> {
    let [
        offer @ ir::Instruction::Optional {
            decider: ir::PlayerRef::Bound(decider),
            body: offered,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Some(ir::Instruction::Effect {
        operation:
            ir::Operation::Shuffle {
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(shuffler)),
                ..
            },
        ..
    }) = offered.instructions.last()
    else {
        return None;
    };
    (decider.0 == visited && shuffler.0 == visited).then_some(offer)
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
    let (player, result) = who_did(condition)?;
    let participants = *scope.participation.0.get(&result)?;
    // A gathered player set can answer who could act, but cannot identify
    // the permanent that player actually sacrificed. Let the receipt owner
    // count and bind the same pre-move objects for this guard (rule 608.2h).
    if scope
        .sacrifice_share
        .is_some_and(|share| share.result == result && share.members.is_none())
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
