//! Rebuild a cast-history branch without repeating the already committed draw.
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    let counts = vizier_content_magic::decode_teamwork_draw_discard(program)?;
    Some(rebuild(
        engine,
        object,
        chooser.unwrap_or(context.controller()),
        counts,
    ))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    counts: (i64, i64),
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(query, object)?;
    if context.controller() != chooser {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    // The closed decoder admits only one immutable source-cost query, constants,
    // and this ordinary request-producing action. Dry evaluation mutates no state.
    for _ in 0..8 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if let Some(mut requests) = super::request::evaluated_requests(&chunk.effects, chooser) {
            if chunk.complete || chunk.fizzled || requests.len() != 2 {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            if !matches!(requests.pop_front(), Some(EvaluationRequest::Draw(request)) if request.player == chooser && request.count == counts.0)
                || !matches!(requests.front(), Some(EvaluationRequest::Discard(request)) if request.player == chooser && request.chooser == chooser && request.count == counts.1)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            // The current stage is the discard. Keep the authentic If frame and
            // ordinary work accounting; never apply the recovered draw again.
            evaluation.requests = requests;
            return Ok(evaluation);
        }
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}
