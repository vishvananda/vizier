//! Rebuild a pinned targeted discover prefix from public target history.
use crate::game::evaluator::{ProgramEffect, sequence::Mode};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{DiscoverInstruction, EvaluationRequest, ProgramEvaluation};
use vizier_core::ObjectId;
#[path = "resolution_evaluation_discover_queries.rs"]
mod queries;

pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    let super::context::Context::Spell {
        spell, definition, ..
    } = &context
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let catalog = engine.pack.catalog();
    let definition = catalog
        .ability(*definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    if !vizier_content_magic::is_discover_procedure(catalog, definition) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    let inputs =
        super::context::spell_queries(query, definition, spell, context.source(query, object)?);
    let queries = queries::Queries::new(engine, &inputs)?;
    let mut evaluation = context.new_evaluation(query)?;
    for _ in 0..program.operations.len() {
        let chunk = evaluation
            .continuation
            .resume(
                &queries,
                engine.pack.ruleset(),
                program,
                Mode::SliceUntilEffect { work: u64::MAX },
            )
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let [ProgramEffect::ResolveDiscover { player, limit }] = chunk.effects.as_slice() {
            evaluation
                .requests
                .push_back(EvaluationRequest::Discover(DiscoverInstruction {
                    player: *player,
                    limit: *limit,
                }));
            return Ok(evaluation);
        }
        if chunk.effects.is_empty()
            || !chunk
                .effects
                .iter()
                .all(|effect| queries.proves_effect(effect))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        evaluation
            .continuation
            .try_map_information_references(|reference| {
                query
                    .resume_information_reference(reference)
                    .ok_or(EngineFault::InvalidInFlightCursor)
            })?;
    }
    Err(EngineFault::InvalidInFlightCursor)
}
