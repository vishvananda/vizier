//! The engine retains completed ballots across later object choices.
//! Subscribe each choice to its own option before emitting the continuation.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::voting_payoff_program::{self, PayoffKind, PayoffProgram};
use vizier_rules::Program;

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::voting::{self, Vote};

use ir::{Instruction, ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet};

#[derive(Debug, Clone, Copy)]
pub(super) enum Stage {
    Open,
    Sacrifice(crate::PermanentType),
    Turns,
    Chosen(u32),
    Control,
    Complete(PayoffKind, u8),
}

fn first(vote: &Vote, instruction: &Instruction) -> Option<Stage> {
    let Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    if let Operation::Sacrifice {
        players: PlayerSet::OpponentsOf(AbilityController),
        objects,
        choose: Some(ir::Count::AsManyAsCan(ir::Expr::Votes(option))),
    } = operation
        && vote.index(option) == Some(0)
    {
        return Some(Stage::Sacrifice(voting::card_type(
            objects.battlefield_filter()?,
        )?));
    }
    if let Operation::Keyword {
        actor: PlayerSet::One(AbilityController),
        action:
            ir::KeywordAction::TakeExtraTurn {
                times: Some(ir::Expr::Votes(option)),
            },
    } = operation
        && vote.index(option) == Some(0)
    {
        return Some(Stage::Turns);
    }
    None
}

fn choice(vote: &Vote, instruction: &Instruction) -> Option<Stage> {
    let Instruction::ForEachPlayer {
        players: PlayerSet::Matching {
            binding: tested,
            condition,
        },
        binding: voter,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let ir::Condition::VotedFor {
        player: ir::PlayerRef::Bound(player),
        option,
    } = condition.as_ref()
    else {
        return None;
    };
    if player.0 != tested.0 || vote.index(option) != Some(1) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (constraints.is_empty() && matches!(objects.battlefield_filter(),
        Some(ir::ObjectFilter::OwnedBy(PlayerSet::One(ir::PlayerRef::Bound(owner)))) if owner.0==voter.0))
        .then_some(Stage::Chosen(result.0))
}

fn transfer(result: u32, instruction: &Instruction) -> Option<Stage> {
    let Instruction::Effect {
        operation:
            Operation::CreateContinuousEffect {
                affected: ir::EffectSubjects::Objects(ObjectSet::Selected(selected)),
                changes,
                duration: ir::Duration::Indefinite,
                evaluation: ir::EffectEvaluation::Snapshot,
                source: ObjectRef::Source,
            },
        ..
    } = instruction
    else {
        return None;
    };
    (selected.0 == result
        && matches!(
            changes.as_slice(),
            [ir::Change::SetController(AbilityController)]
        ))
    .then_some(Stage::Control)
}

fn next(vote: &Vote, instruction: &Instruction) -> Option<Stage> {
    match vote.stage {
        Stage::Open => first(vote, instruction),
        Stage::Sacrifice(kind) => {
            let Instruction::Effect {
                operation:
                    Operation::Discard {
                        players: PlayerSet::OpponentsOf(AbilityController),
                        amount: ir::Expr::Votes(option),
                        random: false,
                    },
                ..
            } = instruction
            else {
                return None;
            };
            (vote.index(option) == Some(1)).then_some(Stage::Complete(
                PayoffKind::OpponentResources,
                1 << (kind as u8),
            ))
        }
        Stage::Turns => choice(vote, instruction),
        Stage::Chosen(result) => transfer(result, instruction),
        Stage::Control => {
            let Instruction::Effect {
                operation:
                    Operation::Move {
                        objects: ObjectSet::One(ObjectRef::Source),
                        destination:
                            ir::MovementDestination::Exile {
                                visibility: ir::ExileVisibility::FaceUp,
                                arrival,
                            },
                        qualifiers,
                    },
                ..
            } = instruction
            else {
                return None;
            };
            (arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty())
                .then_some(Stage::Complete(
                    PayoffKind::VoterTurnsControl { exile_source: true },
                    0,
                ))
        }
        Stage::Complete(..) => None,
    }
}

pub(super) fn advance(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &Instruction,
) -> Option<Lowered<()>> {
    // "Friend or foe" is a choice for each player that has no ballot.
    if let Some(result) = super::friend_or_foe::choose(lowering, scope, instruction) {
        return Some(result);
    }
    let vote = scope.vote.as_mut()?;
    if scope.resolution != Resolution::Spell || scope.extent != Extent::Step {
        return None;
    }
    let Some(stage) = next(vote, instruction) else {
        return if matches!(vote.stage, Stage::Open) {
            None
        } else {
            Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no choice by each voter of this form"),
            )))
        };
    };
    if matches!(stage, Stage::Complete(..)) != scope.final_step {
        return Some(Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no payoff of a ballot at this place"),
        )));
    }
    if matches!(stage, Stage::Control) {
        scope.continuous.push(
            crate::compiler_continuous_effect::captured_controller_contribution(
                crate::compiler_continuous_captures::target_controller_effect_captures(),
            ),
        );
    }
    vote.stage = stage;
    Some(Ok(()))
}

/// The recipient contract replays the same prefix to restore each decision.
/// Any intervening operation or extra input would be lost on resumption.
pub(super) fn finish(
    lowering: &mut Lowering,
    body: &ir::Program,
    vote: Vote,
    program: &mut Program,
) -> Lowered<()> {
    if let Stage::Complete(kind, card_types) = vote.stage {
        let full = voting_payoff_program::build(&PayoffProgram {
            domain: vote.domain,
            kind,
            card_types,
        });
        if program.parameters == full.parameters
            && program.captures.is_empty()
            && program.operations.len() == 4
            && full.operations.starts_with(&program.operations[..3])
        {
            *program = full;
            return Ok(());
        }
    }
    Err(lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("no ballot program of this form"),
    ))
}
