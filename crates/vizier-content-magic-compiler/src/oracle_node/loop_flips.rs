//! One coin for each player of a loop (rule 705): "each player flips a coin"
//! and "flip a coin for each opponent". The flips are one instruction of all
//! visits, so they come before everything that depends on them, and each later
//! instruction is one for all players whose coin gave the named side (rule
//! 608.2e). The loop gathers the players by side.
//!
//! Work: one flip for each player, and one pass of them for each later
//! instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{GATHERED_PLAYERS_CAPTURE, IntegerComparison, Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{body, coin_receipt, flow, player_loop, players, receipt};

/// What happens for the players of each side of the coin.
type Sides<'a> = (&'a ir::CoinOutcome, &'a ir::Program, &'a ir::Program);

/// The lowering of a loop that begins with one coin for each visit. `None` is
/// another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, binding): (&ir::PlayerSet, u32),
    visit: &ir::Program,
) -> Option<Lowered<()>> {
    let (first, rest) = visit.instructions.split_first()?;
    let ir::Instruction::Effect {
        result,
        operation: ir::Operation::FlipCoin { player, protocol },
    } = first
    else {
        return None;
    };
    let sides = if rest.is_empty() {
        None
    } else if let [
        ir::Instruction::If {
            condition:
                ir::Condition::CoinFlip {
                    result: read,
                    outcome,
                },
            then,
            otherwise,
        },
    ] = rest
        && read.0 == result.0
    {
        Some((outcome, then, otherwise))
    } else {
        return None;
    };
    if scope.loop_player.is_some() || !player_loop::batches_among_effects(scope) {
        return None;
    }
    Some(
        flips(
            lowering,
            scope,
            instruction,
            (domain, binding),
            (player, *protocol),
        )
        .and_then(|()| sides.map_or(Ok(()), |sides| by_side(lowering, scope, binding, sides))),
    )
}

fn flips(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, binding): (&ir::PlayerSet, u32),
    (player, protocol): (&ir::PlayerRef, ir::CoinProtocol),
) -> Lowered<()> {
    let mut gathered =
        || receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet);
    let (Some(heads), Some(tails)) = (gathered(), gathered()) else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let flipped = coin_receipt::for_visit(lowering, scope, player, protocol);
        scope.loop_player = None;
        let heads_up = is_one(scope, flipped?);
        let member = |tag| {
            vec![Operation::Capture {
                capture_tag: tag,
                value: item,
            }]
        };
        scope.emitter.push(flow::conditional(
            heads_up,
            false,
            member(heads),
            member(tails),
        ));
        Ok(())
    })?;
    scope.coins.by_player(heads, tails, protocol);
    Ok(())
}

fn is_one(scope: &mut Scope, number: Register) -> Register {
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: number,
        right: one,
        comparison: IntegerComparison::Equal,
    });
    out
}

/// "For each flip you win, ... For each flip you lose, ..." is one instruction
/// for the players of each side.
fn by_side(
    lowering: &mut Lowering,
    scope: &mut Scope,
    binding: u32,
    (outcome, then, otherwise): Sides<'_>,
) -> Lowered<()> {
    for (outcome, act) in [(outcome.clone(), then), (other(outcome), otherwise)] {
        if act.instructions.is_empty() {
            continue;
        }
        let member = ir::LoopBinding(binding);
        let each = ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::Matching {
                binding: member.clone(),
                condition: Box::new(ir::Condition::CoinCameUp {
                    player: Some(ir::PlayerRef::Bound(member.clone())),
                    outcome,
                }),
            },
            binding: member,
            starting_with: None,
            in_chosen_direction: false,
            body: act.clone(),
        };
        body::lower_instruction(lowering, scope, std::slice::from_ref(&each))?;
    }
    Ok(())
}

const fn other(outcome: &ir::CoinOutcome) -> ir::CoinOutcome {
    match outcome {
        ir::CoinOutcome::Won => ir::CoinOutcome::Lost,
        ir::CoinOutcome::Lost => ir::CoinOutcome::Won,
        ir::CoinOutcome::Heads => ir::CoinOutcome::Tails,
        ir::CoinOutcome::Tails => ir::CoinOutcome::Heads,
    }
}
