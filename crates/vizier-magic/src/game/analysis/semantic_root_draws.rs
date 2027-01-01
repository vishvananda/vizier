//! Bind hypothetical current-hand cards to draw facts the recipient cannot
//! identify. The graph keeps draw counts and ordinals; these bindings belong
//! only to an independent root.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use super::SemanticRootHypothesis;
use crate::state::{Happening, HistoryFactKind, HistorySpan, ZoneKind};
use crate::{MagicEngine, SemanticReferenceGraph, SimulationError};

// Only an instructed draw can issue this private receipt. In the journal
// the receipt immediately follows the corresponding live draw. Redaction
// removes the entire receipt, never just its object.
fn valid_receipt(
    graph: &SemanticReferenceGraph,
    index: usize,
    object: crate::SemanticObjectReference,
) -> bool {
    let crate::SemanticObjectReference::Present(handle) = object else {
        return false;
    };
    let fact = &graph.rules_history[index];
    let Some(draw) = graph.rules_history[..index].last() else {
        return false;
    };
    fact.span == HistorySpan::Turn
        && draw.span == HistorySpan::Turn
        && draw.turn == fact.turn
        && graph
            .recipient_hand
            .iter()
            .any(|card| card.handle == handle)
        && matches!(
            draw.kind,
            HistoryFactKind::Drew { player, card: Some(card), ordinal }
                if player == graph.viewer && card == object && ordinal > 0
        )
}

pub(super) fn bindings(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<BTreeMap<(PlayerId, u32), ObjectId>, SimulationError> {
    let redacted = graph
        .rules_history
        .iter()
        .enumerate()
        .filter_map(|(index, fact)| match &fact.kind {
            HistoryFactKind::Happened {
                object,
                happening: Happening::RetainedDraw,
            } if !valid_receipt(graph, index, *object) => {
                Some(Err(SimulationError::InvalidObservation))
            }
            HistoryFactKind::Drew {
                player,
                card: None,
                ordinal,
            } if *player != graph.viewer => Some(Ok((*player, *ordinal))),
            HistoryFactKind::FriendlyTargeted { .. }
            | HistoryFactKind::Happened { .. }
            | HistoryFactKind::PermanentAcquired { .. }
            | HistoryFactKind::Discarded { .. }
            | HistoryFactKind::NonlandPermanentLeft
            | HistoryFactKind::SpellWarped
            | HistoryFactKind::Damage { .. }
            | HistoryFactKind::DamagedThisGame { .. }
            | HistoryFactKind::Died { .. }
            | HistoryFactKind::PermanentLeft { .. }
            | HistoryFactKind::LifeGained { .. }
            | HistoryFactKind::NonlandPermanentEntered { .. }
            | HistoryFactKind::Drew { .. }
            | HistoryFactKind::TappedForAbility { .. }
            | HistoryFactKind::TurnEnded { .. }
            | HistoryFactKind::Tallied { .. }
            | HistoryFactKind::Moved { .. }
            | HistoryFactKind::Paired { .. } => None,
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut bound = BTreeMap::new();
    for (player, draws) in &hypothesis.drawn_hand_slots {
        if *player == graph.viewer || !graph.players.iter().any(|seat| seat.id == *player) {
            return Err(SimulationError::InvalidObservation);
        }
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(*player)));
        if hypothesis.hands.get(player).map(Vec::len) != Some(hand.len()) {
            return Err(SimulationError::InvalidObservation);
        }
        let mut used = BTreeSet::new();
        for (ordinal, slot) in draws {
            let index = usize::try_from(*slot).map_err(|_| SimulationError::WorkBudget)?;
            if !redacted.contains(&(*player, *ordinal)) || !used.insert(index) {
                return Err(SimulationError::InvalidObservation);
            }
            bound.insert(
                (*player, *ordinal),
                *hand.get(index).ok_or(SimulationError::InvalidObservation)?,
            );
        }
    }
    Ok(bound)
}
