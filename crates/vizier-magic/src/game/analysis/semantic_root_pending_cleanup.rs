//! Rederive a turn-boundary hand-size discard on the recipient root.

use super::{pending_meta, record_pending, restore_prior_groups};
use crate::game::hand_size::CleanupDiscardPlan;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
    SemanticPendingCleanupDiscard, SemanticReferenceGraph, SimulationError,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingCleanupDiscard,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || engine.active_player() != Some(choice.decision_player)
        || choice.count == 0
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.in_flight.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    // The chooser is the viewer, or a player whom the viewer controls and
    // whose hand the viewer therefore sees (CR 723.4).
    let hand_handles = if choice.decision_player == graph.viewer {
        graph
            .recipient_hand
            .iter()
            .map(|card| card.handle)
            .collect::<BTreeSet<_>>()
    } else {
        graph
            .visible_other_hands
            .iter()
            .filter(|card| card.owner == choice.decision_player)
            .map(|card| card.handle)
            .collect()
    };
    let choice_handles = choice.candidates.iter().copied().collect::<BTreeSet<_>>();
    if hand_handles != choice_handles || choice_handles.len() != choice.candidates.len() {
        return Err(Error::InvalidObservation);
    }
    if choice.candidates.windows(2).any(|pair| pair[0] >= pair[1]) {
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
    let CleanupDiscardPlan::Choice(expected) =
        crate::game::hand_size::plan(engine).map_err(|_| Error::InvalidObservation)?
    else {
        return Err(Error::InvalidObservation);
    };
    if expected.source.is_some()
        || expected.kind != ObjectGroupChoiceKind::CleanupDiscard
        || expected.minimum != choice.count
        || expected.maximum != choice.count
        || expected.ordered
        || expected.candidates.iter().copied().collect::<BTreeSet<_>>()
            != candidates.iter().copied().collect::<BTreeSet<_>>()
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let outcome = crate::game::hand_size::begin_turn(engine, meta);
    let MagicOutcome::SuspendedObjectGroup(pending) = outcome else {
        return Err(Error::InvalidObservation);
    };
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    if cursor.subject != InFlightSubject::TurnBoundary
        || cursor.decision_player != choice.decision_player
        || !matches!(cursor.stage, InFlightStage::ObjectGroupChoice { .. })
    {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectGroup(pending));
    Ok(())
}

/// Reconstruct a completed cleanup discard for a later turn-boundary choice.
/// Opponent card identities remain hypothesis inputs until the discard commits.
pub(super) fn restore_prior(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    prior: &[crate::SemanticPriorObjectGroup],
    hidden_count: Option<u32>,
) -> Result<Vec<crate::game::in_flight::ObjectGroupSelection>, SimulationError> {
    use crate::game::in_flight::ObjectGroupSelection;
    use SimulationError as Error;
    if prior.len() > 1 {
        return Err(Error::InvalidObservation);
    }
    let cleanup_player = engine.active_player().ok_or(Error::InvalidObservation)?;
    let location = engine.location(crate::state::ZoneKind::Hand, Some(cleanup_player));
    let physical_count = engine.objects_in(location).len();
    let (hand_count, incomplete) = if let Some(domain) = engine.cost_query_regions.as_deref() {
        let context = engine
            .state
            .active_flow_context()
            .map_err(|_| Error::InvalidObservation)?;
        let count = domain
            .count(engine.match_id(), context, location)
            .ok_or(Error::IncompleteKnowledge)?;
        (
            usize::try_from(count).map_err(|_| Error::WorkBudget)?,
            domain.has(location),
        )
    } else {
        (physical_count, false)
    };
    let required = crate::game::hand_size::required_discard_count(engine, hand_count)
        .map_err(|_| Error::InvalidObservation)?;
    let claimed = hidden_count
        .or_else(|| prior.first().map(|choice| choice.minimum))
        .unwrap_or(0);
    if claimed != required {
        return Err(Error::InvalidObservation);
    }
    if required > 0 && incomplete {
        return Err(Error::IncompleteKnowledge);
    }
    if (!prior.is_empty() && cleanup_player != graph.viewer)
        || prior.iter().any(|prior| {
            prior.decision_player != cleanup_player
                || prior.source.is_some()
                || prior.kind != crate::ObjectGroupChoiceKind::CleanupDiscard
                || prior.ordered
                || prior.minimum == 0
                || prior.minimum != prior.maximum
        })
    {
        return Err(Error::InvalidObservation);
    }
    let mut selections = restore_prior_groups(graph, bindings, prior)?;
    if let Some(count) = hidden_count {
        if cleanup_player == graph.viewer
            || !prior.is_empty()
            || count == 0
            || count as usize > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        {
            return Err(Error::InvalidObservation);
        }
        let hand = engine
            .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(cleanup_player)))
            .to_vec();
        if hand.len() < count as usize {
            return Err(Error::InvalidObservation);
        }
        selections.push(ObjectGroupSelection {
            choice: crate::ObjectGroupChoiceSpec {
                source: None,
                kind: crate::ObjectGroupChoiceKind::CleanupDiscard,
                minimum: count,
                maximum: count,
                ordered: false,
                candidates: hand.clone(),
            },
            objects: hand.into_iter().take(count as usize).collect(),
        });
    }
    Ok(selections)
}
