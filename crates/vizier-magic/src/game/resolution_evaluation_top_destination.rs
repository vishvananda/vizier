//! The pinned reorder instruction supplies the shared subset carrier's destination.
//! Its evaluated operands are already retained by the instruction continuation.

use vizier_rules::{ActionKind, Operation};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationValue, ObjectLocation, ProgramEvaluation, ScryInstruction, ZoneKind};

#[cfg(test)]
#[path = "resolution_evaluation_top_destination_tests.rs"]
pub(super) mod tests;

pub(super) fn destination(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &ScryInstruction,
) -> Result<Option<ObjectLocation>, EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let cursor = &evaluation.continuation.cursor;
    let (block, next) = match cursor.frames.last() {
        Some(frame) => (
            crate::game::evaluator::sequence::block_at(&program.operations, &frame.path)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?,
            frame.next,
        ),
        None => (program.operations.as_slice(), cursor.root_next),
    };
    let Some(Operation::ApplyAction {
        kind: ActionKind::ReorderRegionTop,
        inputs,
        ..
    }) = next
        .checked_sub(1)
        .and_then(|index| block.get(index as usize))
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let [player, source, count, destination] = inputs.as_slice() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let value = |register: vizier_rules::Register| {
        evaluation
            .continuation
            .registers
            .values
            .get(usize::from(register.index))
            .and_then(Option::as_ref)
    };
    let Some(&EvaluationValue::Int(stated)) = value(*count) else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if value(*player) != Some(&EvaluationValue::Player(request.player))
        || value(*source)
            != Some(&EvaluationValue::Region(
                engine.location(ZoneKind::Library, Some(request.player)),
            ))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    match value(*destination) {
        Some(EvaluationValue::Region(region))
            if *region == engine.location(ZoneKind::Library, Some(request.player))
                && request.count
                    == crate::game::counted_replacement::scried_number(
                        engine.rules_query(),
                        request.player,
                        stated,
                    )?
                    .min(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)) =>
        {
            Ok(None)
        }
        Some(EvaluationValue::Region(region))
            if *region == engine.location(ZoneKind::Graveyard, Some(request.player))
                && request.count == stated =>
        {
            Ok(Some(*region))
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}
