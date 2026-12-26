//! "Each player discards ..., then draws that many": how many cards one player
//! discarded, for a later instruction (rules 608.2c, 608.2h and 701.9a). A
//! card that a replacement puts in a hidden zone is discarded too (rule
//! 701.9c), so the number is read from the cards before they leave the hands.
//! This holds only while no effect can stop a discard (see `sets53_tests`).
//!
//! Work: one scan of the discarded cards for each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::players;

/// The discard whose per-player numbers a later instruction reads.
#[derive(Debug, Clone, Copy)]
pub(super) struct Share {
    result: u32,
    /// The loop of that discard is being lowered.
    open: bool,
    /// The cards, as they are in the hands.
    cards: Option<Register>,
}

/// The result of the discard of a loop in which each player discards cards
/// of their own: by the discard itself, or after a choice of them.
fn loop_discard(instruction: &ir::Instruction) -> Option<u32> {
    let ir::Instruction::ForEachPlayer { binding, body, .. } = instruction else {
        return None;
    };
    let instructions = body.instructions.as_slice();
    let (result, own) = if let [ir::Instruction::Effect { result, operation }] = instructions {
        let own = matches!(
            operation,
            ir::Operation::Discard {
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(member)),
                random: false,
                ..
            } if member.0 == binding.0
        );
        (result, own)
    } else if let [
        ir::Instruction::Effect {
            result: chosen,
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::Bound(member),
                    ..
                },
        },
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::DiscardObjects {
                    objects: ir::ObjectSet::Selected(selected),
                },
        },
    ] = instructions
    {
        (result, member.0 == binding.0 && selected.0 == chosen.0)
    } else {
        return None;
    };
    (own && result.0 != u32::MAX).then_some(result.0)
}

/// Note the discard that a later instruction of the program asks about.
pub(super) fn expect(scope: &mut Scope, program: &ir::Program) {
    struct Asks(u32, bool);
    impl Visitor for Asks {
        fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
            self.1 |= matches!(set, ir::ObjectSet::MovedBy { result, .. } if result.0 == self.0);
            !self.1
        }
    }
    if scope.discard_share.is_some() {
        return;
    }
    scope.discard_share = program
        .instructions
        .iter()
        .enumerate()
        .find_map(|(at, instruction)| {
            let mut asks = Asks(loop_discard(instruction)?, false);
            for later in &program.instructions[at + 1..] {
                later.walk(&mut asks);
            }
            asks.1.then_some(Share {
                result: asks.0,
                open: false,
                cards: None,
            })
        });
}

/// The loop of `instruction` starts to lower.
pub(super) fn entering(scope: &mut Scope, instruction: &ir::Instruction) {
    let result = loop_discard(instruction);
    if let Some(share) = &mut scope.discard_share {
        share.open = result == Some(share.result);
    }
}

/// Keep the cards that the loop discards, before they leave the hands.
pub(super) fn keep(scope: &mut Scope, cards: Register) {
    if let Some(share) = &mut scope.discard_share
        && share.open
    {
        share.cards.get_or_insert(cards);
    }
}

/// The whole hands of `players`, when a later instruction asks how many cards
/// each of them discards.
pub(super) fn hands(scope: &mut Scope, players: Register) {
    if !scope
        .discard_share
        .is_some_and(|share| share.open && share.cards.is_none())
    {
        return;
    }
    let hands = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.push(Operation::Select {
        out: hands,
        selector: SelectorKind::ObjectsInHandsOfPlayers,
        inputs: vec![players],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    keep(scope, hands);
}

/// "That many": the cards that one player discarded. `None` is another set.
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    // A discard moves the card itself, so both phases name the same cards.
    let ir::ObjectSet::MovedBy {
        result,
        phase: ir::ObjectPhase::Before | ir::ObjectPhase::After,
        player,
    } = objects
    else {
        return None;
    };
    let share = scope
        .discard_share
        .filter(|share| share.result == result.0)?;
    let cards = share.cards?;
    Some(
        lowering
            .field("player", |lowering| {
                players::lower_player(lowering, scope, player)
            })
            .map(|member| {
                let own = scope.emitter.register(ValueType::ObjectSet);
                scope.emitter.require(Capability::CandidateSelection);
                scope.emitter.push(Operation::Select {
                    out: own,
                    selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                    inputs: vec![cards, member],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                });
                let number = scope.emitter.register(ValueType::Int);
                scope.emitter.push(Operation::Query {
                    out: number,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![own],
                });
                number
            }),
    )
}
