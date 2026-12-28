//! Rebuild the canonical conditional discard while its hand is still unchanged.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    vizier_content_magic::decode_discard_followup(program)
        .or_else(|| vizier_content_magic::optional_discard_followup::decode(program))?;
    Some(rebuild(
        engine,
        object,
        chooser.unwrap_or(context.controller()),
    ))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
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
    // This exact shape queries only the current hand size and performs no
    // mutation before its one discard. The retained If frame is intentional.
    let optional = vizier_content_magic::optional_discard_followup::decode(program).is_some();
    // Reaching this discard proves acceptance of the exact optional wrapper.
    // It has no preceding mutation; reconstruct its answer through the same VM.
    for _ in 0..16 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if let Some(requests) = super::request::evaluated_requests(&chunk.effects, chooser) {
            if optional && let Some(EvaluationRequest::ValueChoice(request)) = requests.front() {
                if requests.len() != 1
                    || request.player != chooser
                    || request.domain != vizier_rules::ScalarChoiceKind::Boolean
                    || request.result != 6
                    || chunk.complete
                    || chunk.fizzled
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                super::value_choice::validate_instruction(engine, &evaluation, *request)?;
                evaluation.continuation.registers.values[usize::from(request.result)] =
                    Some(EvaluationValue::Bool(true));
                continue;
            }
            if !matches!(requests.front(), Some(EvaluationRequest::Discard(request)) if request.player == chooser && request.chooser == chooser && request.count == 1)
                || requests.len() != 1
                || chunk.complete
                || chunk.fizzled
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests = requests;
            return Ok(evaluation);
        }
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}
