//! Bind a batch's committed sacrifice count for its following instructions.

use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, EvaluationValue, MagicEventKind, ObjectReference, ProgramEvaluation,
    ZoneMoveReason,
};
use std::collections::BTreeSet;

pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    effects: &[ProgramEffect],
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let [ProgramEffect::CoreAction(CoreActionEffect::BatchSacrifice { objects })] = effects else {
        return Ok(());
    };
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::selected_sacrifice::observes_batch(program) {
        return Ok(());
    }
    let requested = objects
        .iter()
        .filter_map(|object| match object {
            ObjectReference::Live(id) => Some(*id),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<BTreeSet<_>>();
    let performed = events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch.transitions.as_slice()),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            transition.reason == ZoneMoveReason::Sacrifice
                && requested.contains(&transition.old_object)
        })
        .count();
    let count = i64::try_from(performed).map_err(|_| EngineFault::ProgramEvaluation)?;
    evaluation.continuation.state.captures.insert(
        vizier_rules::PERFORMED_SACRIFICES_CAPTURE,
        EvaluationValue::Int(count),
    );
    Ok(())
}
