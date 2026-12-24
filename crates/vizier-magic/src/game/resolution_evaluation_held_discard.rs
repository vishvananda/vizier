//! A discard that a generic program makes, whose card's owner chooses where the
//! card goes (rules 614.1 and 701.9a).
//!
//! The answer is needed before any move of the instruction. The cursor keeps
//! the evaluation from before it, so that the answer evaluates the same
//! instruction again and the planner of the discard reads the placement.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::{Step, context, resolution_prefix, stage_prepared};
use crate::game::command::{BoundaryPlan, BoundaryPreparation};
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::in_flight::InFlightStage;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{CauseRef, EvaluationRequest, ObjectReference, ProgramEvaluation, ZoneKind};

/// The instructions of one resolution that a rebuild reads at most.
const MAXIMUM_REBUILD_STEPS: usize = 64;
const REBUILD_WORK: u64 = 16_384;

/// The step of the instructions that `plan` performs. `before` is the
/// evaluation that has not yet reached them.
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    plan: BoundaryPlan,
    evaluation: &mut ProgramEvaluation,
    before: ProgramEvaluation,
) -> Result<Step, EngineFault> {
    let (plan, decision) = match view.prepare_boundary_plan(plan)? {
        BoundaryPreparation::Ready(plan) => (*plan, None),
        BoundaryPreparation::Discard {
            player,
            source,
            cards,
            ..
        } => {
            *evaluation = before;
            evaluation.awaits_discard_placement = true;
            (
                resolution_prefix(view, object),
                Some((
                    player,
                    InFlightStage::DiscardPlacementChoice {
                        source: Some(source),
                        cards,
                    },
                )),
            )
        }
        BoundaryPreparation::DrawSelection { .. }
        | BoundaryPreparation::OutsideCard { .. }
        | BoundaryPreparation::DrawReplacement { .. } => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
    };
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

/// A held discard that a rebuild reached.
pub(super) struct Rebuilt {
    pub(super) evaluation: ProgramEvaluation,
    /// An earlier instruction showed one of the cards to the players.
    pub(super) revealed: bool,
}

/// Evaluate the resolution from its start to the instruction that discards
/// `cards`, without performing anything. The earlier instructions are part of
/// the state. The one choice that can lie between is the object choice whose
/// answer is the discarded cards. `None` is a resolution that does not wait at
/// a held discard of these cards.
pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Option<Rebuilt> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return None;
    }
    let context = context::Context::load(query, object).ok()?;
    let mut evaluation = super::modal_prefix::rebuild(
        engine,
        object,
        super::modal_prefix::retained_position(engine, object),
    )
    .ok()?;
    let mut revealed = false;
    for _ in 0..MAXIMUM_REBUILD_STEPS {
        let before = evaluation.clone();
        let chunk = context
            .resume(query, object, &mut evaluation, REBUILD_WORK)
            .ok()?;
        if chunk.fizzled {
            return None;
        }
        if let Some(requests) =
            super::request::evaluated_requests(&chunk.effects, context.controller())
        {
            if requests.len() != 1
                || !matches!(
                    requests.front(),
                    Some(EvaluationRequest::ObjectSelection(_))
                )
            {
                return None;
            }
            evaluation.requests = requests;
            super::object_selection::replay_answer(engine, object, &mut evaluation, cards).ok()?;
            continue;
        }
        if discards(engine, &chunk.effects, cards) {
            let mut evaluation = before;
            evaluation.awaits_discard_placement = true;
            return Some(Rebuilt {
                evaluation,
                revealed,
            });
        }
        if chunk.complete || evaluation.continuation.cursor == before.continuation.cursor {
            return None;
        }
        revealed |= chunk.effects.iter().any(|effect| {
            if let ProgramEffect::RevealObjects { objects, .. } = effect {
                cards
                    .iter()
                    .any(|card| objects.contains(&ObjectReference::Live(*card)))
            } else {
                false
            }
        });
    }
    None
}

/// Whether `waiting`, the evaluation that a cursor keeps, stands at the held
/// discard that `rebuilt` reached. The work slices of the resolution decide how
/// many instructions without an effect the two have passed, so compare what
/// each of them yields next.
pub(in crate::game) fn same_point(
    engine: &MagicEngine,
    object: ObjectId,
    rebuilt: &ProgramEvaluation,
    waiting: &ProgramEvaluation,
) -> bool {
    let next = |evaluation: &ProgramEvaluation| {
        let query = engine.rules_query();
        let context = context::Context::load(query, object).ok()?;
        let mut evaluation = evaluation.clone();
        for _ in 0..MAXIMUM_REBUILD_STEPS {
            let before = evaluation.continuation.cursor.clone();
            let chunk = context
                .resume(query, object, &mut evaluation, REBUILD_WORK)
                .ok()?;
            if !chunk.effects.is_empty() {
                return Some((chunk.effects, evaluation));
            }
            if chunk.complete || evaluation.continuation.cursor == before {
                return None;
            }
        }
        None
    };
    rebuilt == waiting
        || rebuilt.awaits_discard_placement
            && waiting.awaits_discard_placement
            && next(rebuilt).is_some_and(|reached| next(waiting) == Some(reached))
}

/// Whether these effects discard each of `cards`.
fn discards(engine: &MagicEngine, effects: &[ProgramEffect], cards: &[ObjectId]) -> bool {
    !cards.is_empty()
        && cards.iter().all(|card| {
            effects.iter().any(|effect| {
                let ProgramEffect::CoreAction(action) = effect else {
                    return false;
                };
                if let CoreActionEffect::DiscardObject { object } = action {
                    *object == ObjectReference::Live(*card)
                } else if let CoreActionEffect::DiscardHands { players, .. } = action {
                    players.iter().any(|player| {
                        engine
                            .objects_in(engine.location(ZoneKind::Hand, Some(*player)))
                            .contains(card)
                    })
                } else {
                    false
                }
            })
        })
}
