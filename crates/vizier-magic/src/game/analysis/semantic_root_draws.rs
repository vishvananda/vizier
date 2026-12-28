//! Bind hypothetical current-hand cards to draw facts the recipient cannot
//! identify. The graph keeps draw counts and ordinals; these bindings belong
//! only to an independent root.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use super::SemanticRootHypothesis;
use crate::state::{HistoryFactKind, ZoneKind};
use crate::{MagicEngine, SemanticReferenceGraph, SimulationError};

pub(super) fn bindings(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<BTreeMap<(PlayerId, u32), ObjectId>, SimulationError> {
    let redacted = graph
        .rules_history
        .iter()
        .filter_map(|fact| match &fact.kind {
            HistoryFactKind::Drew {
                player,
                card: None,
                ordinal,
            } if *player != graph.viewer => Some((*player, *ordinal)),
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
        .collect::<BTreeSet<_>>();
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
