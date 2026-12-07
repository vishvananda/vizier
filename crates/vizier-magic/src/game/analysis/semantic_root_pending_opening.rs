#![forbid(clippy::wildcard_enum_match_arm)]
//! Restores a private opening-hand bottom choice from chooser-bound hand rows.

use super::{pending_meta, record_pending};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticPendingOpeningBottom,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingOpeningBottom,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(Error::InvalidObservation);
    }
    let hand_handles = graph
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    if (!choice.begins_on_battlefield && choice.candidates.len() != hand_handles.len())
        || !choice
            .candidates
            .iter()
            .all(|handle| hand_handles.contains(handle))
    {
        return Err(Error::InvalidObservation);
    }
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (player, expected) =
        crate::game::mulligan_choice::current_choice(engine).ok_or(Error::InvalidObservation)?;
    let candidate_set = candidates.iter().copied().collect::<BTreeSet<_>>();
    let expected_set = expected.candidates.iter().copied().collect::<BTreeSet<_>>();
    if player != choice.decision_player
        || expected.minimum
            != if choice.begins_on_battlefield {
                0
            } else {
                choice.count
            }
        || (expected.kind == crate::ObjectGroupChoiceKind::PutPermanentFromHand)
            != choice.begins_on_battlefield
        || expected.maximum != choice.count
        || candidate_set.len() != candidates.len()
        || expected_set != candidate_set
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    engine.in_flight = Some(
        InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            choice.decision_player,
            InFlightSubject::OpeningHand,
            expected,
        )
        .map_err(|_| Error::InvalidObservation)?,
    );
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_group_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectGroup(pending));
    Ok(())
}
