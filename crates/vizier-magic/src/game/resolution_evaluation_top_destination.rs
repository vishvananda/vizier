//! The pinned reorder instruction supplies the shared subset carrier's destination.
//! Its evaluated operands are already retained by the instruction continuation.

use vizier_core::PlayerId;
use vizier_rules::{ActionKind, Operation};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationValue, ObjectLocation, ProgramEvaluation, ScryInstruction, ZoneKind};

#[cfg(test)]
#[path = "resolution_evaluation_top_destination_tests.rs"]
pub(super) mod tests;

/// The chooser is carried by the request. The library may be an opponent's.
pub(super) struct Window {
    pub owner: PlayerId,
    pub moved_to: Option<ObjectLocation>,
}

pub(super) fn destination(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &ScryInstruction,
) -> Result<Window, EngineFault> {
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
    if value(*player) != Some(&EvaluationValue::Player(request.player)) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let Some(&EvaluationValue::Region(library)) = value(*source) else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    // The caster's choice of an opponent must survive restoration.
    // A changed answer naming the chooser cannot become an ordinary scry.
    let prefix = &block[..next as usize - 1];
    if let Some(Operation::ApplyAction {
        kind: ActionKind::InspectLibraryTop,
        inputs: look,
        ..
    }) = prefix.last()
        && let [viewer, inspected, size] = look.as_slice()
        && viewer == player
        && viewer != inspected
    {
        let Some(&EvaluationValue::Player(owner)) = value(*inspected) else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if size != count
            || destination != source
            || request.count != stated
            || !engine
                .rules_query()
                .resolution_opponents(request.player)
                .contains(&owner)
            || library != engine.location(ZoneKind::Library, Some(owner))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        return Ok(Window {
            owner,
            moved_to: None,
        });
    }
    if library != engine.location(ZoneKind::Library, Some(request.player)) {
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
            Ok(Window {
                owner: request.player,
                moved_to: None,
            })
        }
        Some(EvaluationValue::Region(region))
            if *region == engine.location(ZoneKind::Graveyard, Some(request.player))
                && request.count == stated =>
        {
            Ok(Window {
                owner: request.player,
                moved_to: Some(*region),
            })
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}
