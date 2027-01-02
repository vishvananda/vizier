//! A discard that a generic program makes, whose card's owner chooses where the
//! card goes (rules 614.1 and 701.9a).
//!
//! The answer is needed before any move of the instruction. The cursor keeps
//! the evaluation from before it, so that the answer evaluates the same
//! instruction again and the planner of the discard reads the placement.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::{Step, context, resolution_prefix, stage_prepared, staged_prefix};
use crate::game::command::{BoundaryPlan, BoundaryPreparation};
use crate::game::evaluator::{CoreActionEffect, ObjectSetZoneChange, ProgramEffect};
use crate::game::in_flight::{InFlightAction, InFlightStage};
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
    before: &ProgramEvaluation,
) -> Result<Step, EngineFault> {
    let (plan, decision) = match view.prepare_boundary_plan(plan)? {
        BoundaryPreparation::Ready(plan) => (*plan, None),
        BoundaryPreparation::Discard {
            player,
            source,
            cards,
            ..
        } => {
            // The instructions before the discard change nothing, so the
            // cursor can stand directly before it.
            let context = context::Context::load(view.rules_query(), object)?;
            *evaluation = staged_prefix::act::before_effect(view, &context, object, before.clone())
                .unwrap_or_else(|_| before.clone());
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

/// Whether `cursor` holds a discard that a rebuild reaches from the state, so
/// that the pause needs no record.
pub(super) fn from_state(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let InFlightStage::DiscardPlacementChoice { cards, .. } = &cursor.stage else {
        return false;
    };
    cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| evaluation.awaits_discard_placement)
        && cursor
            .subject
            .object_opt()
            .is_some_and(|object| from_start(engine, object, cards).is_some())
}

/// The evaluation that waits before the instruction that discards `cards`.
pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Option<Rebuilt> {
    from_start(engine, object, cards).or_else(|| from_record(engine, object, cards))
}

/// An answer or an effect before the discard is in the record of the pause.
fn from_record(engine: &MagicEngine, object: ObjectId, cards: &[ObjectId]) -> Option<Rebuilt> {
    let mode = super::modal_prefix::retained_position(engine, object);
    let mut evaluation = staged_prefix::act::rebuild(engine, object, mode).ok()?;
    let query = engine.rules_query();
    let chunk = context::Context::load(query, object)
        .ok()?
        .resume(query, object, &mut evaluation.clone(), REBUILD_WORK)
        .ok()?;
    evaluation.awaits_discard_placement = true;
    discards(engine, &chunk.effects, cards).then_some(Rebuilt {
        evaluation,
        revealed: false,
    })
}

/// Evaluate the resolution from its start to the instruction that discards
/// `cards`, without performing anything. The earlier instructions are part of
/// the state. The one choice that can lie between is the object choice whose
/// answer is the discarded cards. `None` is a resolution that does not wait at
/// a held discard of these cards.
fn from_start(engine: &MagicEngine, object: ObjectId, cards: &[ObjectId]) -> Option<Rebuilt> {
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
            && (staged_prefix::act::same_pending(engine, rebuilt, waiting)
                || next(rebuilt).is_some_and(|reached| next(waiting) == Some(reached)))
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
                } else if let CoreActionEffect::ObjectSetZoneChange {
                    objects,
                    procedure:
                        ObjectSetZoneChange::Discard | ObjectSetZoneChange::SacrificeAndDiscard,
                } = action
                {
                    objects.contains(&ObjectReference::Live(*card))
                } else {
                    false
                }
            })
        })
}
