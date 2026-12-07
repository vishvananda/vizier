//! Bind recipient hand identities to independent opening witnesses.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::ZoneKind;
use crate::{AnalysisHandle, MagicEngine, SemanticReferenceGraph, SimulationError};
use std::collections::{BTreeMap, VecDeque, btree_map::Entry};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

/// Bind the viewer's exact hand by definition multiplicity, not row order.
/// Hand rows carry recipient identities; native opening witnesses may occur
/// in a different order, and each duplicate must consume a distinct witness.
pub(super) fn bind(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let recipient_hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(graph.viewer)));
    if recipient_hand.len() != graph.recipient_hand.len() {
        return Err(SimulationError::InvalidObservation);
    }
    let mut by_definition = index(engine, graph.viewer)?;
    for card in &graph.recipient_hand {
        let object = by_definition
            .get_mut(&card.definition)
            .and_then(VecDeque::pop_front)
            .ok_or(SimulationError::InvalidObservation)?;
        if bindings.insert(card.handle, object).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    if by_definition.values().any(|objects| !objects.is_empty()) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

/// Other hand rows are ordered by recipient handle. Bind each visible copy
/// by definition before the choice is restored and its visibility rechecked.
pub(super) fn bind_visible_others(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let mut hands = BTreeMap::new();
    for card in &graph.visible_other_hands {
        if card.owner == graph.viewer || !graph.players.iter().any(|row| row.id == card.owner) {
            return Err(SimulationError::InvalidObservation);
        }
        let hand = match hands.entry(card.owner) {
            Entry::Occupied(hand) => hand.into_mut(),
            Entry::Vacant(hand) => hand.insert(index(engine, card.owner)?),
        };
        let object = hand
            .get_mut(&card.definition)
            .and_then(VecDeque::pop_front)
            .ok_or(SimulationError::InvalidObservation)?;
        if bindings.insert(card.handle, object).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

fn index(
    engine: &MagicEngine,
    player: PlayerId,
) -> Result<BTreeMap<CardDefId, VecDeque<ObjectId>>, SimulationError> {
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
    let mut by_definition = BTreeMap::<_, VecDeque<_>>::new();
    for object in hand {
        let definition = engine
            .card_definition(*object)
            .ok_or(SimulationError::InvalidObservation)?;
        by_definition
            .entry(definition)
            .or_default()
            .push_back(*object);
    }
    Ok(by_definition)
}
