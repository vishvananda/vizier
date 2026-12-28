//! Reconstruct canonical Learn branch values without committing prior proposals.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ScalarChoiceKind;

pub(super) fn rebuild_component_evaluation(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, player, true)
}

pub(in crate::game::resolution_evaluation) fn try_rebuild_discard(
    engine: &MagicEngine,
    object: ObjectId,
    player: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    if !vizier_content_magic::decode_learn(program) {
        return None;
    }
    Some(rebuild(
        engine,
        object,
        player.unwrap_or(context.controller()),
        false,
    ))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    lesson: bool,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::super::context::Context::load(query, object)?;
    if context.controller() != player || !query.is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::decode_learn(program) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut answers = if lesson {
        vec![true]
    } else {
        vec![false, true]
    }
    .into_iter();
    let mut available = 16_384u64;
    for _ in 0..1024 {
        if evaluation.continuation.cursor.frames.is_empty()
            && program
                .operations
                .get(evaluation.continuation.cursor.root_next as usize)
                .is_some_and(super::super::target_tap_prefix::committed)
        {
            super::super::target_tap_prefix::resume(
                engine,
                &context,
                object,
                &mut evaluation,
                &mut available,
            )?;
            continue;
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(requests) = super::super::request::evaluated_requests(&chunk.effects, player) {
            if let Some(EvaluationRequest::ValueChoice(request)) = requests.front() {
                if request.player != player
                    || request.domain != ScalarChoiceKind::Boolean
                    || requests.len() != 1
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                let answer = answers.next().ok_or(EngineFault::InvalidInFlightChoices)?;
                evaluation.continuation.registers.values[usize::from(request.result)] =
                    Some(EvaluationValue::Bool(answer));
            } else if answers.len() == 0
                && requests.len() == 1
                && (matches!(requests.front(), Some(EvaluationRequest::OutsideCard(request)) if lesson && request.player == player)
                    || matches!(requests.front(), Some(EvaluationRequest::Discard(request)) if !lesson && request.player == player && request.chooser == player && request.count == 1))
            {
                evaluation.requests = requests;
                super::super::request::validate(engine, &evaluation)?;
                return Ok(evaluation);
            } else if requests.len() != 1
                || !(matches!(requests.front(), Some(EvaluationRequest::Draw(_)))
                    || matches!(requests.front(), Some(EvaluationRequest::Damage(request)) if request.result.is_none() && request.progress.is_none()))
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}
