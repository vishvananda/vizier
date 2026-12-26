//! Several players who face a villainous choice do so one at a time in turn
//! order: a player chooses and performs the whole option, and then the next
//! player chooses (rules 701.55a and 701.55d, an exception to rule 608.2e).
//! One loop over the players holds the choice and its options. Work: one
//! visit for each player, and a first pass over the players when the set
//! names them by a test.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{GATHERED_PLAYERS_CAPTURE, Operation, ValueType};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{players, receipt};

/// The lowering of a loop whose body is a villainous choice of its player. The
/// result is `None` for every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseAction {
                    actor: ir::PlayerSet::One(ir::PlayerRef::Bound(actor)),
                    villainous: true,
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (actor.0 == binding).then(|| visits(lowering, scope, instruction, domain, binding, body, false))
}

/// The whole body for each player in turn order, one visit after another.
/// `reports` lets a move of a visit report its arrival to that visit.
pub(super) fn visits(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
    reports: bool,
) -> Lowered<()> {
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("loop over players inside a loop over players"),
        ));
    }
    let mut visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let mut order = None;
    // A test of the players is read once, before the first choice changes
    // anything (rule 608.2h).
    if !matches!(
        domain,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) {
        let Some(set) =
            receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            ));
        };
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            scope.emitter.push(Operation::Capture {
                capture_tag: set,
                value: item,
            });
        });
        order = Some(receipt::load(scope, set, ValueType::PlayerSet));
        visited = players::Visited::gathered();
    }
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        order,
        |scope, item| {
            scope.loop_player = Some((binding, item));
            // A move of a visit can then report its arrival to that visit.
            if reports {
                scope.emitter.set_pass_block(true);
            }
            let lowered = lowering.field("body", |lowering| lower_program(lowering, scope, body));
            if reports {
                scope.emitter.set_pass_block(false);
            }
            scope.loop_player = None;
            lowered
        },
    )
}
