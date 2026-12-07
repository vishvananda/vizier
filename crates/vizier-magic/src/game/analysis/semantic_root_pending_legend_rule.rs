//! Restore the proved live legend group without replaying its boundary.
use std::collections::BTreeMap;

use super::destruction_protection::replay_sba_history;
use super::{pending_meta, record_pending};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticPendingLegendRule, SemanticReferenceGraph,
    SimulationError,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingLegendRule,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.len() < 2
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.chosen.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.prior_protections.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.in_flight.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handles: &[AnalysisHandle]| {
        handles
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
            .collect::<Result<Vec<_>, _>>()
    };
    let candidates = bind(&choice.candidates)?;
    let chosen = bind(&choice.chosen)?;
    let protections =
        replay_sba_history(engine, graph, bindings, &chosen, &choice.prior_protections)?;
    let (_, chooser, expected) = crate::game::state_based_choice::choice_after_with_protections(
        engine,
        &chosen,
        &protections,
    )
    .ok_or(Error::InvalidObservation)?;
    if chooser != choice.decision_player
        || !crate::game::object_choice::same_candidate_set(&expected, &candidates)
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::TurnBoundary,
        chooser,
        InFlightStage::ObjectChoice { candidates, chosen },
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.rule_replacement_selections = protections;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_choice_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectChoice(pending));
    Ok(())
}
