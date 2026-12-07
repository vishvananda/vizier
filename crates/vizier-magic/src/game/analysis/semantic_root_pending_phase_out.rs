//! Recover a public targeted subset without repeating its earlier connives.

use super::{pending_meta, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
    SemanticPendingObjectGroup, SemanticReferenceGraph, SimulationError,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    use SimulationError as Error;
    if choice.kind != ObjectGroupChoiceKind::PhaseOutSubset {
        return Ok(false);
    }
    if !choice.prior.is_empty()
        || !choice.inspected.is_empty()
        || choice.source.is_some()
        || choice.candidates.is_empty()
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.candidates.iter().collect::<BTreeSet<_>>().len() != choice.candidates.len()
    {
        return Err(Error::InvalidObservation);
    }
    let evaluation = crate::game::resolution_evaluation::rebuild_phase_out_prefix(
        engine,
        subject.object(),
        choice.decision_player,
    )
    .map_err(|_| Error::InvalidObservation)?;
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            if !graph.battlefield.iter().any(|row| row.handle == *handle) {
                return Err(Error::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(subject.object()),
        ObjectGroupChoiceSpec {
            source: None,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates,
        },
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
