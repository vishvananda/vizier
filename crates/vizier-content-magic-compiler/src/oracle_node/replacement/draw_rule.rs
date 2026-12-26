//! A draw that a rule replaces with a short body (rules 121.6 and 614.11): the
//! draw is not performed and the steps of the body happen in its place. Each
//! instruction of the body is one step, and another instruction is refused.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    DrawRule, DrawRulePlayer, DrawRuleStep, MAXIMUM_DRAW_RULE_STEPS, ProtectedPlayers,
    RestrictionKind,
};

use super::{Lowered, Lowering, NodeAbility, NodeCapability, prevention};
use crate::gather::Gather as _;
use crate::oracle_node::{mechanic_cast, players, vocabulary};

const GAP: &str = "no program in place of a draw but draws, life loss, source counters and a win";

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    kind: ir::ReplacedPlayerEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
    first_each_turn: bool,
) -> Lowered<NodeAbility> {
    let except_first = matches!(kind, ir::ReplacedPlayerEvent::DrawExceptFirstInDrawStep);
    // The record of the first draw of a turn leaves out the draw step's own.
    if (!except_first && !matches!(kind, ir::ReplacedPlayerEvent::Draw))
        || (first_each_turn && !except_first)
    {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::player(kind)));
    }
    let Some(players) = prevention::protected_players(recipients) else {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::player(kind)));
    };
    let recorded = lowering.recorded();
    let rule = match rule(lowering, players, body) {
        Ok(rule) => rule,
        Err(refusal) => {
            return lowering.or_instead(recorded, |lowering| {
                let turns = (except_first, first_each_turn);
                super::event_body::in_place_of_draw(lowering, players, turns, body, refusal)
            });
        }
    };
    let rule = DrawRule {
        except_first_in_draw_step: except_first,
        first_each_turn,
        ..rule
    };
    let program = mechanic_cast::restriction(RestrictionKind::ReplaceDraw, &rule.operands());
    if !rule.is_valid() || crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse("Program", body, NodeCapability::Engine(GAP)));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// The instructions of a body, with each group in place of its wrapper, and
/// the number of times the body cancels the draw.
pub(super) struct Instructions<'a> {
    pub(super) cancels: usize,
    pub(super) others: Vec<&'a ir::Instruction>,
}

pub(super) fn instructions(body: &ir::Program) -> Instructions<'_> {
    let mut flat = Instructions {
        cancels: 0,
        others: Vec::new(),
    };
    let mut pending: Vec<_> = body.instructions.iter().rev().gather();
    while let Some(instruction) = pending.pop() {
        if let ir::Instruction::Group(inner) = instruction {
            pending.extend(inner.instructions.iter().rev());
        } else if let ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change: ir::EventChange::Cancel,
                },
            ..
        } = instruction
        {
            flat.cancels += 1;
        } else {
            flat.others.push(instruction);
        }
    }
    flat
}

/// The player who may keep the draw: the drawing player.
pub(super) fn is_drawing(player: &ir::PlayerSet, watched: ProtectedPlayers) -> bool {
    matches!(player, ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        || (watched == ProtectedPlayers::Controller && players::is_controller(player))
}

fn rule(
    lowering: &mut Lowering,
    watched: ProtectedPlayers,
    body: &ir::Program,
) -> Lowered<DrawRule> {
    let flat = instructions(body);
    if let [only] = flat.others.as_slice() {
        if let ir::Instruction::Optional {
            decider,
            body: inner,
        } = only
        {
            let inner = instructions(inner);
            let decider = ir::PlayerSet::One(decider.clone());
            if !is_drawing(&decider, watched) || flat.cancels + inner.cancels == 0 {
                return Err(lowering.refuse("Instruction", only, NodeCapability::Engine(GAP)));
            }
            return Ok(DrawRule {
                players: watched,
                optional: true,
                except_first_in_draw_step: false,
                first_each_turn: false,
                steps: steps(lowering, watched, &inner.others)?,
            });
        }
        if let ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseAction {
                    actor,
                    options,
                    villainous: false,
                },
            ..
        } = only
        {
            if let Some((cancels, replacing)) = replacing_option(watched, options)
                && is_drawing(actor, watched)
                && flat.cancels + cancels > 0
            {
                return Ok(DrawRule {
                    players: watched,
                    optional: true,
                    except_first_in_draw_step: false,
                    first_each_turn: false,
                    steps: steps(lowering, watched, &replacing)?,
                });
            }
            return Err(lowering.refuse("Instruction", only, NodeCapability::Engine(GAP)));
        }
    }
    if flat.cancels != 1 {
        return Err(lowering.refuse("Program", body, NodeCapability::Engine(GAP)));
    }
    Ok(DrawRule {
        players: watched,
        optional: false,
        except_first_in_draw_step: false,
        first_each_turn: false,
        steps: steps(lowering, watched, &flat.others)?,
    })
}

/// Of two options, the one that does not merely draw the card, with the times
/// it cancels the draw.
pub(super) fn replacing_option(
    watched: ProtectedPlayers,
    options: &[ir::Operand],
) -> Option<(usize, Vec<&ir::Instruction>)> {
    let [ir::Operand::Program(first), ir::Operand::Program(second)] = options else {
        return None;
    };
    let replacing = if merely_draws(watched, second) {
        first
    } else if merely_draws(watched, first) {
        second
    } else {
        return None;
    };
    let replacing = instructions(replacing);
    Some((replacing.cancels, replacing.others))
}

/// Whether the option is only to draw the card.
pub(super) fn merely_draws(watched: ProtectedPlayers, option: &ir::Program) -> bool {
    matches!(instructions(option).others.as_slice(), [only]
        if matches!(step(watched, only), Some(DrawRuleStep::Draw { count: 1 })))
}

fn steps(
    lowering: &mut Lowering,
    watched: ProtectedPlayers,
    instructions: &[&ir::Instruction],
) -> Lowered<Vec<DrawRuleStep>> {
    let mut steps = Vec::new();
    for instruction in instructions {
        let Some(step) = step(watched, instruction) else {
            return Err(lowering.refuse("Instruction", *instruction, NodeCapability::Engine(GAP)));
        };
        if steps.len() == MAXIMUM_DRAW_RULE_STEPS {
            return Err(lowering.refuse(
                "Instruction",
                *instruction,
                NodeCapability::Engine("no body of more than four steps in place of a draw"),
            ));
        }
        steps.push(step);
    }
    Ok(steps)
}

fn step(watched: ProtectedPlayers, instruction: &ir::Instruction) -> Option<DrawRuleStep> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    let player = |players: &ir::PlayerSet| {
        if players::is_controller(players) {
            Some(DrawRulePlayer::Controller)
        } else {
            matches!(players, ir::PlayerSet::One(ir::PlayerRef::EventSubject))
                .then_some(DrawRulePlayer::Drawing)
        }
    };
    let amount = |amount: &ir::Expr| {
        let ir::Expr::Constant(value) = amount else {
            return None;
        };
        u32::try_from(*value).ok().filter(|value| *value > 0)
    };
    if let ir::Operation::Draw {
        players,
        amount: count,
    } = operation
    {
        // Only the drawing player draws in place of their own draw.
        return is_drawing(players, watched)
            .then(|| u16::try_from(amount(count)?).ok())
            .flatten()
            .map(|count| DrawRuleStep::Draw { count });
    }
    if let ir::Operation::LoseLife {
        players,
        amount: life,
    } = operation
    {
        return Some(DrawRuleStep::LoseLife {
            player: player(players)?,
            amount: amount(life)?,
        });
    }
    if let ir::Operation::Keyword {
        actor,
        action: ir::KeywordAction::WinGame,
    } = operation
    {
        return is_drawing_controller(actor, watched).then_some(DrawRuleStep::WinGame);
    }
    if let ir::Operation::PutCounters { placements } = operation {
        let [placement] = placements.as_slice() else {
            return None;
        };
        if !matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        ) || placement.selection.is_some()
        {
            return None;
        }
        return Some(DrawRuleStep::SourceCounters {
            counter: vocabulary::resolved_counter(&placement.kind)?.runtime_tag(),
            amount: amount(&placement.amount)?,
        });
    }
    None
}

/// Whether "you" in the body is the controller.
fn is_drawing_controller(actor: &ir::PlayerSet, watched: ProtectedPlayers) -> bool {
    players::is_controller(actor)
        || (watched == ProtectedPlayers::Controller
            && matches!(actor, ir::PlayerSet::One(ir::PlayerRef::EventSubject)))
}
