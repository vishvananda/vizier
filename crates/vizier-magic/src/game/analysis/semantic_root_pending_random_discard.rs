//! Condition one observed random discard on a root-owned draw transcript.

use super::super::{pending_meta, record_pending};
use crate::game::in_flight::{InFlightStage, InFlightSubject, RandomDiscardWitness};
use crate::game::random_discard::RandomDiscardInstruction;
use crate::game::random_discard::RandomDiscardWitnessExt as _;
use crate::state::{DiscardCause, ZoneKind};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingDiscardPlacement,
    SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDiscardPlacement,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let SemanticPendingSubject::ResolutionSpell(spell_handle) = choice.subject else {
        return Err(Error::InvalidObservation);
    };
    let hand = graph
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    let selected = choice.cards.iter().copied().collect::<BTreeSet<_>>();
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || graph.resolving.is_some()
        || graph.stack.last().map(|entry| entry.object) != Some(spell_handle)
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || choice.cards.is_empty()
        || choice.cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || selected.len() != choice.cards.len()
        || !selected.is_subset(&hand)
        || !graph
            .battlefield
            .iter()
            .any(|row| row.handle == choice.source)
        || engine.in_flight.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let spell = *bindings
        .get(&spell_handle)
        .ok_or(Error::InvalidObservation)?;
    let source = *bindings
        .get(&choice.source)
        .ok_or(Error::InvalidObservation)?;
    let cards = choice
        .cards
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if engine
        .objects_in(engine.location(ZoneKind::Stack, None))
        .last()
        != Some(&spell)
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut trial = engine.clone();
    if !matches!(
        trial.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::SuspendedDiscardPlacement(_)
    ) || trial.state != engine.state
    {
        return Err(Error::InvalidObservation);
    }
    let mut cursor = trial.in_flight.take().ok_or(Error::InvalidObservation)?;
    let InFlightStage::DiscardPlacementChoice {
        source: Some(trial_source),
        cards: trial_cards,
    } = &cursor.stage
    else {
        return Err(Error::InvalidObservation);
    };
    let [witness] = cursor.random_discard_witnesses.as_slice() else {
        return Err(Error::InvalidObservation);
    };
    let candidates = witness.event.candidates.clone();
    let hand_location = engine.location(ZoneKind::Hand, Some(choice.decision_player));
    let hand_cards = engine.objects_in(hand_location);
    if cursor.subject != InFlightSubject::TurnBoundary
        || cursor.decision_player != choice.decision_player
        || cursor.meta.player != choice.command_player
        || *trial_source != source
        || trial_cards.len() != cards.len()
        || witness.player != choice.decision_player
        || witness.count != i64::from(choice.random_count)
        || witness.cause != DiscardCause::Effect
        || witness.event.rng_before != engine.state.rng
        || candidates.iter().copied().collect::<BTreeSet<_>>()
            != hand_cards.iter().copied().collect::<BTreeSet<_>>()
    {
        return Err(Error::InvalidObservation);
    }
    let instruction = RandomDiscardInstruction {
        player: choice.decision_player,
        count: i64::from(choice.random_count),
        cause: DiscardCause::Effect,
        library_top: Vec::new(),
        selection: None,
    };
    let conditioned = RandomDiscardWitness::conditioned(
        &instruction,
        witness.event.game,
        witness.event.region,
        candidates,
        cards.clone(),
        engine.state.rng,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.stage = InFlightStage::DiscardPlacementChoice {
        source: Some(source),
        cards,
    };
    cursor.random_discard_witnesses = vec![conditioned];
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_discard_placement_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(
        engine,
        meta,
        MagicOutcome::SuspendedDiscardPlacement(pending),
    );
    Ok(())
}
