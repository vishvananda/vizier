//! Who did an instruction that several players perform, for a later
//! instruction that names them: "each opponent who can't", "each player who
//! discarded a card this way".
//!
//! A player can discard exactly while their hand has a card, and can sacrifice
//! exactly while they control a permanent of the printed kind (rules 608.2d and
//! 609.3). So the players who do the instruction are known before it: one
//! visit of each player gathers them into a set.
//!
//! Work: one visit of each player for each named instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    Capability, GATHERED_PLAYERS_CAPTURE, IntegerComparison, Operation, QueryKind, Register,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::values::query_int;
use super::{flow, joint_step, participation, players, receipt};

/// The instruction results that the conditions of one program name.
#[derive(Debug, Default)]
pub(super) struct Named {
    /// Named by a test of one player.
    members: BTreeSet<u32>,
    /// Named only by a count of the opponents who did not.
    failures: BTreeSet<u32>,
}

impl Named {
    pub(super) fn of(program: &ir::Program) -> Self {
        let mut named = Self::default();
        program.walk(&mut named);
        named
    }

    pub(super) fn contains(&self, result: u32) -> bool {
        self.members.contains(&result) || self.failures.contains(&result)
    }
}

impl Visitor for Named {
    fn condition(&mut self, condition: &ir::Condition) -> bool {
        if let Some((_, result)) = participation::who_did(condition) {
            self.members.insert(result);
        }
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        if let ir::Expr::CountPlayers(players) = expr
            && let Some(result) = joint_step::failed_opponents(players)
        {
            self.failures.insert(result);
            return false;
        }
        true
    }
}

/// What a player must have to do the instruction.
enum Act<'a> {
    Discard,
    Sacrifice(&'a ir::ObjectFilter),
}

struct Performed<'a> {
    result: u32,
    act: Act<'a>,
    players: &'a ir::PlayerSet,
    /// The loop's name for the player, when the instruction is in a loop.
    binding: Option<u32>,
}

/// Gather the players who do `instruction`, when a later one names them.
pub(super) fn record(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let Some(performed) = performed(instruction) else {
        return Ok(());
    };
    let Some(named) = &scope.named_takers else {
        return Ok(());
    };
    // `joint_step` counts the opponents who could not discard one card from
    // the discard itself.
    let counted = !named.members.contains(&performed.result)
        && matches!(performed.act, Act::Discard)
        && matches!(performed.players, ir::PlayerSet::OpponentsOf(..));
    if !named.contains(performed.result) || counted || scope.loop_player.is_some() {
        return Ok(());
    }
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, performed.players)
    })?;
    let Some(set) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    // A name that no printed loop uses.
    let binding = performed.binding.unwrap_or(u32::MAX - 1);
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let can = match performed.act {
            Act::Discard => Ok(holds_a_card(scope, item)),
            Act::Sacrifice(filter) => {
                let payer = ir::PlayerRef::Bound(ir::LoopBinding(binding));
                accepted_payment::can_sacrifice(lowering, scope, (&payer, filter))
            }
        };
        scope.loop_player = None;
        can.map(|can| {
            scope.emitter.open_block();
            scope.emitter.push(Operation::Capture {
                capture_tag: set,
                value: item,
            });
            let operations = scope.emitter.close_block();
            scope
                .emitter
                .push(flow::conditional(can, false, operations, Vec::new()));
        })
    })?;
    scope.participation.gathered(performed.result, set);
    Ok(())
}

/// Whether the player's hand has a card.
pub(super) fn holds_a_card(scope: &mut Scope, player: Register) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let size = query_int(scope, QueryKind::PlayerHandSize, player);
    let one = scope.emitter.constant(1);
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: one,
    });
    holds
}

fn performed(instruction: &ir::Instruction) -> Option<Performed<'_>> {
    if let ir::Instruction::ForEachPlayer {
        players,
        binding,
        body,
        ..
    } = instruction
    {
        let [ir::Instruction::Effect { result, operation }] = body.instructions.as_slice() else {
            return None;
        };
        let (act, own) = act(operation)?;
        let bound = matches!(
            own,
            ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding.0
        );
        return (bound && several(players)).then_some(Performed {
            result: result.0,
            act,
            players,
            binding: Some(binding.0),
        });
    }
    let ir::Instruction::Effect { result, operation } = instruction else {
        return None;
    };
    let (act, players) = act(operation)?;
    several(players).then_some(Performed {
        result: result.0,
        act,
        players,
        binding: None,
    })
}

fn several(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::All
            | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
            | ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    )
}

/// The act of a discard or a sacrifice of a printed number, and who does it.
fn act(operation: &ir::Operation) -> Option<(Act<'_>, &ir::PlayerSet)> {
    if let ir::Operation::Discard {
        players,
        amount: ir::Expr::Constant(1..),
        ..
    } = operation
    {
        return Some((Act::Discard, players));
    }
    let ir::Operation::Sacrifice {
        players,
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose:
            Some(
                ir::Count::AsManyAsCan(ir::Expr::Constant(1..))
                | ir::Count::Exactly(ir::Expr::Constant(1..)),
            ),
    } = operation
    else {
        return None;
    };
    Some((Act::Sacrifice(filter), players))
}
