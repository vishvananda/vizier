#![forbid(clippy::wildcard_enum_match_arm)]
//! Restore a chooser-visible multiplayer placement from permitted and hypothesized answers.

use super::{multiplayer_group, pending_meta, record_pending, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingDiscardPlacement,
    SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use SimulationError as Error;
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

#[path = "semantic_root_pending_evaluated_placement.rs"]
mod evaluated;
pub(in crate::game::analysis) use evaluated::install_revealed_hand;
#[path = "semantic_root_pending_random_discard.rs"]
mod random;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDiscardPlacement,
    hypothesis: &crate::SemanticRootHypothesis,
) -> Result<(), SimulationError> {
    if choice.origin != crate::SemanticDiscardPlacementOrigin::Legacy {
        // An evaluated discard waits inside its resolution. One that waits
        // before the resolution started is a spell without an evaluation.
        if choice.origin == crate::SemanticDiscardPlacementOrigin::EvaluatedDiscard
            && graph.resolving.is_none()
        {
            return restore_spell(engine, graph, bindings, players, choice);
        }
        return evaluated::restore(engine, graph, bindings, players, choice);
    }
    if choice.random_count != 0 {
        return random::restore(engine, graph, bindings, players, choice);
    }
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !matches!(
            choice.subject,
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
        )
        || choice.prior.len() > 64
        || choice.cards.is_empty()
        || choice.cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.in_flight.is_some()
        || !graph
            .battlefield
            .iter()
            .any(|row| row.handle == choice.source)
    {
        return Err(Error::InvalidObservation);
    }
    let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
        restore_subject(engine, graph, bindings, choice.subject)?
    else {
        return Err(Error::InvalidObservation);
    };
    if !crate::game::multiplayer_group_history::supports(engine, spell) {
        return Err(Error::InvalidObservation);
    }
    let hand = graph
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    let selected = choice.cards.iter().copied().collect::<BTreeSet<_>>();
    if selected.len() != choice.cards.len() || !selected.is_subset(&hand) {
        return Err(Error::InvalidObservation);
    }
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
    let source = *bindings
        .get(&choice.source)
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_discard_placement_choice(
        &engine.state,
        meta,
        choice.decision_player,
        restore_subject(engine, graph, bindings, choice.subject)?,
        Some(source),
        cards.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    multiplayer_group::restore_prefix(
        engine,
        graph,
        bindings,
        hypothesis,
        spell,
        multiplayer_group::Prefix {
            groups: &choice.prior,
            placements: &choice.prior_placements,
            target: multiplayer_group::Target::Placement(choice.decision_player, source, &cards),
        },
    )?;
    if crate::game::multiplayer_group_history::current_discard_placement(engine, spell)
        != Some((choice.decision_player, source, cards))
    {
        return Err(Error::InvalidObservation);
    }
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

/// A spell that waits at the turn boundary performed nothing. The pass that
/// resolves it must make this pause again from the root's own state.
fn restore_spell(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDiscardPlacement,
) -> Result<(), SimulationError> {
    let SemanticPendingSubject::ResolutionSpell(handle) = choice.subject else {
        return Err(Error::InvalidObservation);
    };
    let hand = graph
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    let selected = choice.cards.iter().copied().collect::<BTreeSet<_>>();
    let spell = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.random_count != 0
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || choice.cards.is_empty()
        || choice.cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || selected.len() != choice.cards.len()
        || !selected.is_subset(&hand)
        || graph.stack.last().map(|entry| entry.object) != Some(handle)
        || !graph
            .battlefield
            .iter()
            .any(|row| row.handle == choice.source)
        || engine.in_flight.is_some()
        || engine
            .objects_in(engine.location(crate::state::ZoneKind::Stack, None))
            .last()
            != Some(&spell)
    {
        return Err(Error::InvalidObservation);
    }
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
    let source = *bindings
        .get(&choice.source)
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut trial = engine.clone();
    if !matches!(
        trial.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::SuspendedDiscardPlacement(pending)
            if pending.player == choice.decision_player
                && pending.cards.iter().copied().collect::<BTreeSet<_>>()
                    == cards.iter().copied().collect::<BTreeSet<_>>()
    ) || trial.state != engine.state
        || crate::game::discard_replacement::discard_source(
            engine.rules_query(),
            choice.decision_player,
        )
        .ok()
        .flatten()
            != Some(source)
    {
        return Err(Error::InvalidObservation);
    }
    let mut cursor = InFlightAction::for_discard_placement_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::TurnBoundary,
        Some(source),
        cards,
    )
    .map_err(|_| Error::InvalidObservation)?;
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
