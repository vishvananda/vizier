//! Reconstruct blight's continuation from its exact pinned program, without drawing again.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{BlightInstruction, EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    if context.controller() != chooser {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let decoded =
        vizier_content_magic::decode_blight(program).ok_or(EngineFault::InvalidInFlightCursor)?;
    // The decoder admits only constants, one value-free draw, blight, and Return.
    // Draw proposals are already committed facts; the interpreter does no hidden lookup.
    for _ in 0..program.operations.len() {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if let Some(request) = super::blight::evaluated_request(&chunk.effects) {
            if request
                != EvaluationRequest::PerformBlight(BlightInstruction {
                    controller: chooser,
                    amount: decoded.amount,
                })
                || chunk.complete
                || chunk.fizzled
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests.push_back(request);
            return Ok(evaluation);
        }
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}
