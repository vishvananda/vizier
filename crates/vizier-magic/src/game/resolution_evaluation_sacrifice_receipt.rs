//! Bind a batch's committed sacrifices for its following instructions: their
//! number and the permanents as they last existed (rules 608.2c and 608.2h).

use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, EvaluationValue, MagicEventKind, ObjectReference, ProgramEvaluation,
    ZoneMoveReason,
};
use std::collections::BTreeSet;
use vizier_core::ObjectId;

pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    effects: &[ProgramEffect],
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let [ProgramEffect::CoreAction(CoreActionEffect::BatchSacrifice { objects })] = effects else {
        return Ok(());
    };
    let requested = objects
        .iter()
        .filter_map(|object| match object {
            ObjectReference::Live(id) => Some(*id),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<BTreeSet<_>>();
    record(engine, evaluation, &requested, events)
}

/// Record what the sacrifice of `requested` did. Work is linear in the events.
pub(super) fn record(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    requested: &BTreeSet<ObjectId>,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let counted = vizier_content_magic::selected_sacrifice::observes_batch(program);
    let collected = program
        .captures
        .iter()
        .any(|capture| capture.tag == vizier_rules::SACRIFICED_OBJECTS_CAPTURE);
    if !counted && !collected {
        return Ok(());
    }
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
        .collect::<Vec<_>>();
    let captures = &mut evaluation.continuation.state.captures;
    if counted {
        let count = i64::try_from(performed.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        captures.insert(
            vizier_rules::PERFORMED_SACRIFICES_CAPTURE,
            EvaluationValue::Int(count),
        );
    }
    if collected {
        let permanents = performed
            .iter()
            .map(|transition| ObjectReference::LastKnown(transition.last_known.id))
            .collect::<Vec<_>>();
        captures.insert(
            vizier_rules::SACRIFICED_OBJECTS_CAPTURE,
            EvaluationValue::ObjectSet(permanents),
        );
    }
    Ok(())
}
