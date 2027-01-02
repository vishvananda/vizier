//! CR 903.9b for a resolution that runs by instructions.
//!
//! The owner answers before the instruction that would put their commander
//! into a hand or a library. The earlier instructions are committed and do not
//! run again. The cursor keeps the evaluation from before the instruction, so
//! the answer evaluates it once more and moves the cards once.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::{
    InFlightAction, InFlightStage, InFlightSubject, Prefix, Step, context,
    departure::{commit_departure, preview_departure},
    resolution_prefix, run, stage_prepared, staged_prefix, validate,
};
use crate::game::command::faulted;
use crate::game::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
    commander_redirect,
};
use crate::state::{CauseRef, MagicEventKind, ProgramEvaluation};

/// Whether this stage asks the owner of a commander.
pub(super) fn asks(stage: &InFlightStage) -> bool {
    matches!(
        stage,
        InFlightStage::ObjectGroupChoice {
            kind: ObjectGroupChoiceKind::CommanderReturn,
            ..
        }
    )
}

/// Whether a resolution waits at the question before one of its instructions.
pub(in crate::game) fn active(cursor: &InFlightAction) -> bool {
    cursor.evaluation.is_some()
        && matches!(cursor.subject, InFlightSubject::ResolutionAbility(_))
        && asks(&cursor.stage)
}

/// Whether a recipient can rebuild the wait from what the views record.
pub(in crate::game) fn rebuilds(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    validate(engine, cursor).is_ok()
        && cursor.evaluation.as_ref().is_some_and(|waiting| {
            let object = cursor.subject.object();
            staged_prefix::act::rebuild(engine, object, waiting.mode_ordinal)
                .is_ok_and(|rebuilt| staged_prefix::act::same_pending(engine, &rebuilt, waiting))
        })
}

/// Give a restored question of a resolving object its evaluation. A
/// resolution that was planned at once has not begun, so it has none.
pub(in crate::game) fn restore(
    engine: &MagicEngine,
    cursor: &mut InFlightAction,
    mode: Option<u32>,
) -> Result<(), EngineFault> {
    let object = cursor.subject.object();
    if engine.rules_query().is_resolving_object(object) {
        cursor.subject = InFlightSubject::ResolutionAbility(object);
        cursor.evaluation = Some(staged_prefix::act::rebuild(engine, object, mode)?);
    } else if mode.is_some() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

/// Hold a step that would put a commander into a hand or a library, until its
/// owner has answered. `before` is the evaluation that the step began with.
pub(super) fn hold(
    view: &MagicEngine,
    object: ObjectId,
    context: &context::Context<'_>,
    (evaluation, before): (&mut ProgramEvaluation, ProgramEvaluation),
    cause: CauseRef,
    step: Step,
) -> Result<Step, EngineFault> {
    let Some((player, spec)) = commander_redirect::unanswered(view, &step.initial.mutations)?
    else {
        return Ok(step);
    };
    *evaluation = staged_prefix::act::before_effect(view, context, object, before)?;
    let (state, initial, events) =
        stage_prepared(view, object, cause, resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            player,
            InFlightStage::ObjectGroupChoice {
                source: spec.source,
                kind: spec.kind,
                minimum: spec.minimum,
                maximum: spec.maximum,
                ordered: spec.ordered,
                candidates: spec.candidates,
            },
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

/// The resolution goes on after an answer, with the evaluation that waited.
pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> Option<MagicOutcome> {
    let evaluation = engine
        .in_flight
        .as_ref()
        .filter(|cursor| active(cursor))?
        .evaluation
        .clone()?;
    Some(run(engine, meta, object, evaluation, None))
}

/// A player leaves while the question waits. The instruction has done
/// nothing, so the resolution reads it again in the game without that player,
/// and keeps the answers of the other owners. It ends if its controller left.
pub(super) fn concede(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref().filter(|cursor| active(cursor))?;
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    let waiting = cursor.evaluation.as_ref()?;
    let mode = waiting.mode_ordinal;
    let record = staged_prefix::act::progress(engine, waiting);
    if engine.rules_query().controller(object) == Some(meta.player) {
        return Some(commit_departure(engine, meta, departure));
    }
    let mut plan = resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let evaluation = match preview_departure(engine, object, cause, &plan).and_then(|state| {
        engine.query_staged_state(state, |view| {
            staged_prefix::act::again(view, object, mode, record)
        })
    }) {
        Ok(evaluation) => evaluation,
        Err(error) => return Some(faulted(error)),
    };
    Some(run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    ))
}
