//! "For each other opponent, you may create ...": the controller answers once
//! for each visited player, and no answer changes anything. The creation is
//! then one event for the players of the accepted offers (rule 608.2f). "Exile
//! those tokens" names all of them, so one delayed trigger follows it (rule
//! 603.7c), and none follows when the controller accepted no offer.
//!
//! Work: one question for each player, and one pass over the accepted ones.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{GATHERED_PLAYERS_CAPTURE, Operation, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{accepted_payment, tests_payment};
use super::{body, flow, joint_step, player_loop, players, receipt};

/// An offer to the controller, and what follows the accepted ones.
struct Offer<'a> {
    /// The result by which the text names the answer.
    answer: &'a ir::ResultId,
    creation: &'a ir::Program,
    created: &'a ir::ResultId,
    /// The delayed trigger of the created tokens.
    later: Option<&'a ir::Program>,
}

/// The lowering of a loop in which the controller may create tokens for each
/// visited player. `None` is another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, binding): (&ir::PlayerSet, u32),
    visit: &ir::Program,
) -> Option<Lowered<()>> {
    let offer = offer(visit, binding)?;
    if scope.loop_player.is_some() || !player_loop::batches_among_effects(scope) {
        return None;
    }
    Some(
        ask(lowering, scope, instruction, (domain, binding), &offer)
            .and_then(|()| act(lowering, scope, binding, &offer)),
    )
}

fn offer(visit: &ir::Program, binding: u32) -> Option<Offer<'_>> {
    let (first, rest) = visit.instructions.split_first()?;
    let ir::Instruction::Effect {
        result: answer,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: true,
            },
    } = first
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body: creation,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            result: created,
            operation: ir::Operation::CreateTokens { .. },
        },
    ] = creation.instructions.as_slice()
    else {
        return None;
    };
    let later = if rest.is_empty() {
        None
    } else if let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = rest
        && tests_payment(condition, answer) == Some(false)
        && otherwise.instructions.is_empty()
        && follows_all(then, binding)
    {
        Some(then)
    } else {
        return None;
    };
    Some(Offer {
        answer,
        creation,
        created,
        later,
    })
}

/// A delayed trigger that names no visited player is one for all visits.
fn follows_all(then: &ir::Program, binding: u32) -> bool {
    let [instruction] = then.instructions.as_slice() else {
        return false;
    };
    matches!(
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::CreateDelayedTrigger { .. },
            ..
        }
    ) && joint_step::holds_for_all(instruction, binding)
}

/// Gather the players whose offer the controller accepts.
fn ask(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (domain, binding): (&ir::PlayerSet, u32),
    offer: &Offer<'_>,
) -> Lowered<()> {
    let Some(accepted) =
        receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let controller = scope.controller();
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let yes = accepted_payment::ask(scope, controller);
        scope.loop_player = None;
        let member = Operation::Capture {
            capture_tag: accepted,
            value: item,
        };
        scope
            .emitter
            .push(flow::conditional(yes, false, vec![member], Vec::new()));
    });
    scope.participation.gathered(offer.answer.0, accepted);
    Ok(())
}

/// One creation for all accepted offers, and its delayed trigger.
fn act(lowering: &mut Lowering, scope: &mut Scope, binding: u32, offer: &Offer<'_>) -> Lowered<()> {
    let member = ir::LoopBinding(binding);
    let each = ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::Matching {
            binding: member.clone(),
            condition: Box::new(ir::Condition::PlayerTook {
                player: ir::PlayerRef::Bound(member.clone()),
                result: offer.answer.clone(),
            }),
        },
        binding: member,
        starting_with: None,
        in_chosen_direction: false,
        body: offer.creation.clone(),
    };
    body::lower_instruction(lowering, scope, std::slice::from_ref(&each))?;
    let Some(later) = offer.later else {
        return Ok(());
    };
    let created = ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Created(offer.created.clone()))),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    };
    let nothing = ir::Program {
        instructions: Vec::new(),
    };
    flow::lower_if(lowering, scope, &created, later, &nothing)
}

#[cfg(test)]
#[path = "controller_offers_tests.rs"]
mod tests;
