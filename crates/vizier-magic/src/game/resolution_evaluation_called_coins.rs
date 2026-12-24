//! Ask for the call before each flip of a series that ends at the first loss
//! (rules 705.1 and 608.2c). Each flip is committed with its call. The loss
//! leaves the number of flips won in the capture that later instructions read.
//!
//! The series is the first instruction of its program, so the position of a
//! pause is rebuilt from the program and the number of wins.

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, DIE_RESULT_CAPTURE, Operation, Program, choice_prefix::read_only};

use super::{Step, context::Context, resolution_prefix, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, random_outcome};
use crate::state::{
    CalledCoinFlipEvent, CalledCoinSeriesInstruction, CauseRef, DecisionValue, EvaluationRequest,
    EvaluationValue, MagicEventKind, ObjectReference, ProgramEvaluation, RulesSource,
};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;
pub(in crate::game) const CALLS: &[DecisionValue] =
    &[DecisionValue::Bool(false), DecisionValue::Bool(true)];

pub(in crate::game) fn current(cursor: &InFlightAction) -> Option<CalledCoinSeriesInstruction> {
    let EvaluationRequest::CalledCoinSeries(series) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(*series)
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().and_then(current).is_some()
}

/// The place of the series among the top-level operations, if only reads
/// come before it.
fn series_position(program: &Program) -> Option<usize> {
    let position = program
        .operations
        .iter()
        .position(|operation| !read_only(operation))?;
    matches!(
        program.operations.get(position),
        Some(Operation::ApplyAction {
            kind: ActionKind::FlipUntilLoss,
            ..
        })
    )
    .then_some(position)
}

pub(super) fn instruction(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    player: PlayerId,
) -> Result<CalledCoinSeriesInstruction, EngineFault> {
    let position = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .and_then(series_position)
        .ok_or(INVALID)?;
    let cursor = &evaluation.continuation.cursor;
    if usize::try_from(cursor.root_next).ok() != position.checked_add(1)
        || !cursor.frames.is_empty()
    {
        return Err(INVALID);
    }
    Ok(CalledCoinSeriesInstruction {
        player,
        wins: 0,
        last_win: None,
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: CalledCoinSeriesInstruction,
) -> Result<(), EngineFault> {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Err(INVALID);
    };
    let InFlightStage::ValueChoice { candidates } = &cursor.stage else {
        return Err(INVALID);
    };
    let evaluation = cursor.evaluation.as_ref().ok_or(INVALID)?;
    let expected = instruction(engine, evaluation, request.player)?;
    if !engine.rules_query().is_resolving_object(object)
        || cursor.decision_player != expected.player
        || candidates != CALLS
        || evaluation.requests.len() != 1
        || (request.wins == 0 && request.last_win.is_some())
    {
        return Err(INVALID);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    request: CalledCoinSeriesInstruction,
) -> Result<Step, EngineFault> {
    let (state, initial, events) =
        stage_prepared(view, object, cause, resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.player,
            InFlightStage::ValueChoice {
                candidates: CALLS.to_vec(),
            },
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    let result = plan_call(engine, cursor, selected);
    let (evaluation, plan) = match result {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let object = cursor.subject.object();
    run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}

fn plan_call(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> Result<(ProgramEvaluation, BoundaryPlan), EngineFault> {
    let DecisionValue::Bool(call_heads) = selected else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let mut request = current(cursor).ok_or(INVALID)?;
    validate(engine, cursor, request)?;
    let mut evaluation = cursor.evaluation.clone().ok_or(INVALID)?;
    let ordinal = request
        .wins
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (_, _, event) = random_outcome::binary(engine, engine.state.rng)?;
    let MagicEventKind::RandomOutcome(random) = event else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let settled = CalledCoinFlipEvent {
        random: *random,
        player: request.player,
        call_heads,
        ordinal,
    };
    let mut plan = if settled.won() {
        request.last_win = Some(engine.state.next_event);
        request.wins = ordinal;
        *evaluation.requests.front_mut().ok_or(INVALID)? =
            EvaluationRequest::CalledCoinSeries(request);
        BoundaryPlan::default()
    } else {
        evaluation.requests.pop_front();
        let wins = i64::try_from(request.wins).map_err(|_| EngineFault::ProgramEvaluation)?;
        let continuation = &mut evaluation.continuation.state;
        continuation.invalid_captures.remove(&DIE_RESULT_CAPTURE);
        continuation
            .captures
            .insert(DIE_RESULT_CAPTURE, EvaluationValue::Int(wins));
        BoundaryPlan::default()
    };
    plan.before
        .insert(0, MagicEventKind::CalledCoinFlip(Box::new(settled)));
    Ok((evaluation, plan))
}

pub(in crate::game) fn verify_committed(
    engine: &MagicEngine,
) -> Result<Option<&CalledCoinFlipEvent>, EngineFault> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(request) = current(cursor) else {
        return Ok(None);
    };
    validate(engine, cursor, request)?;
    let Some(anchor) = request.last_win else {
        return if request.wins == 0 {
            Ok(None)
        } else {
            Err(INVALID)
        };
    };
    // Each answer commits a batch. Seek its receipt directly to keep prompt
    // reissue logarithmic in the retained journal size.
    let batches = engine.batches();
    let batch = batches
        .partition_point(|batch| batch.first_event <= anchor)
        .checked_sub(1)
        .and_then(|index| batches.get(index))
        .ok_or(INVALID)?;
    let index = batch
        .events
        .binary_search_by_key(&anchor, |event| event.sequence)
        .map_err(|_| INVALID)?;
    let event = &batch.events[index];
    let MagicEventKind::CalledCoinFlip(flip) = &event.kind else {
        return Err(INVALID);
    };
    if event.provenance.source
        != RulesSource::Object(ObjectReference::Live(cursor.subject.object()))
        || flip.player != request.player
        || flip.ordinal != request.wins
        || !flip.won()
    {
        return Err(INVALID);
    }
    Ok(Some(flip))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    wins: u64,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return Err(INVALID);
    }
    let context = Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
    let [
        ProgramEffect::FlipCoins {
            caller: Some(caller),
            until_loss: true,
            ..
        },
    ] = chunk.effects.as_slice()
    else {
        return Err(INVALID);
    };
    if *caller != player {
        return Err(INVALID);
    }
    let mut request = instruction(engine, &evaluation, player)?;
    request.wins = wins;
    evaluation
        .requests
        .push_back(EvaluationRequest::CalledCoinSeries(request));
    Ok(evaluation)
}
