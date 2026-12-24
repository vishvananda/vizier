//! Install virtual witnesses alongside the sampled physical opening inventory.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use super::{SemanticRootHypothesis, SemanticSetup, SimulationError, setup_error};
use crate::state::{MagicEventKind, RegionPlacement, ZoneKind};
use crate::{
    AnalysisHandle, SemanticHiddenCardSlot as Slot, SemanticNamedConjureKnowledge as Knowledge,
    SemanticReferenceGraph,
};

#[derive(Default)]
pub(super) struct HiddenConjuredCards(BTreeMap<Slot, CardDefId>);

impl HiddenConjuredCards {
    pub(super) fn assign(
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
    ) -> Result<Self, SimulationError> {
        use SimulationError::InvalidObservation;
        if graph.named_conjured_cards.is_empty() {
            return Ok(Self::default());
        }
        let visible = visible_slots(graph, hypothesis)?;
        let reserved: BTreeSet<_> = visible.values().copied().collect();
        let needed: BTreeSet<_> = graph
            .named_conjured_cards
            .iter()
            .filter_map(|fact| match fact.knowledge {
                Knowledge::Visible(_) => None,
                Knowledge::Anonymous(_) => Some((fact.owner, fact.definition)),
            })
            .collect();
        let mut available = BTreeMap::<_, VecDeque<_>>::new();
        if !needed.is_empty() {
            for (zone, players) in [
                (ZoneKind::Library, &hypothesis.libraries),
                (ZoneKind::Hand, &hypothesis.hands),
            ] {
                for (&owner, cards) in players {
                    for (index, &definition) in cards.iter().enumerate() {
                        let key = (owner, definition);
                        if needed.contains(&key) {
                            let slot = slot(owner, zone, index)?;
                            if !reserved.contains(&slot) {
                                available.entry(key).or_default().push_back(slot);
                            }
                        }
                    }
                }
            }
        }
        let mut slots = BTreeMap::new();
        for fact in &graph.named_conjured_cards {
            match fact.knowledge {
                Knowledge::Visible(handle) => {
                    let slot = *visible.get(&handle).ok_or(InvalidObservation)?;
                    if slots.insert(slot, fact.definition).is_some() {
                        return Err(InvalidObservation);
                    }
                }
                Knowledge::Anonymous(count) => {
                    let pool = available
                        .get_mut(&(fact.owner, fact.definition))
                        .ok_or(InvalidObservation)?;
                    for _ in 0..count.get() {
                        let slot = pool.pop_front().ok_or(InvalidObservation)?;
                        slots.insert(slot, fact.definition);
                    }
                }
            }
        }
        Ok(Self(slots))
    }

    pub(super) fn contains(&self, owner: PlayerId, zone: ZoneKind, index: usize) -> bool {
        u32::try_from(index).is_ok_and(|index| self.0.contains_key(&Slot { owner, zone, index }))
    }

    pub(super) fn install(
        &self,
        setup: &mut SemanticSetup,
        hypothesis: &SemanticRootHypothesis,
    ) -> Result<(), SimulationError> {
        let mut cards = self
            .0
            .iter()
            .map(|(slot, definition)| {
                let index = match slot.zone {
                    ZoneKind::Hand => slot.index,
                    ZoneKind::Library => {
                        let length = u32::try_from(hypothesis.libraries[&slot.owner].len())
                            .map_err(|_| SimulationError::WorkBudget)?;
                        length
                            .checked_sub(slot.index + 1)
                            .ok_or(SimulationError::InvalidObservation)?
                    }
                    ZoneKind::Graveyard
                    | ZoneKind::Battlefield
                    | ZoneKind::Stack
                    | ZoneKind::Exile
                    | ZoneKind::Command
                    | ZoneKind::Ante => return Err(SimulationError::InvalidObservation),
                };
                Ok((slot.owner, slot.zone, index, *definition))
            })
            .collect::<Result<Vec<_>, _>>()?;
        cards.sort_unstable();
        for (owner, zone, index, definition) in cards {
            let engine = setup.engine();
            let id = engine
                .state
                .objects()
                .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
                .map_err(|_| SimulationError::WorkBudget)?[0];
            let card = crate::game::conjured_card::card(
                engine,
                id,
                definition,
                owner,
                engine.location(zone, Some(owner)),
            )
            .ok_or(SimulationError::InvalidObservation)?;
            setup
                .stage(vec![MagicEventKind::ObjectCreated {
                    object: Box::new(card),
                    placement: RegionPlacement::Position(index),
                }])
                .map_err(setup_error)?;
        }
        Ok(())
    }
}

fn slot(owner: PlayerId, zone: ZoneKind, index: usize) -> Result<Slot, SimulationError> {
    Ok(Slot {
        owner,
        zone,
        index: u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?,
    })
}

/// Match hand rows in the order used by the production root binder. A public
/// library position consumes its exact slot, even among several identical names.
fn visible_slots(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<BTreeMap<AnalysisHandle, Slot>, SimulationError> {
    use SimulationError::InvalidObservation;
    let mut hands = BTreeMap::<_, VecDeque<_>>::new();
    for (&owner, cards) in &hypothesis.hands {
        for (index, &definition) in cards.iter().enumerate() {
            hands
                .entry((owner, definition))
                .or_default()
                .push_back(slot(owner, ZoneKind::Hand, index)?);
        }
    }
    let hand_rows = graph
        .recipient_hand
        .iter()
        .map(|row| (row.handle, graph.viewer, row.definition))
        .chain(
            graph
                .visible_other_hands
                .iter()
                .map(|row| (row.handle, row.owner, row.definition)),
        );
    let mut slots = BTreeMap::new();
    for (handle, owner, definition) in hand_rows {
        let slot = hands
            .get_mut(&(owner, definition))
            .and_then(VecDeque::pop_front)
            .ok_or(InvalidObservation)?;
        if slots.insert(handle, slot).is_some() {
            return Err(InvalidObservation);
        }
    }
    for row in crate::game::analysis::semantic_named_conjure::library_rows(graph) {
        if hypothesis
            .libraries
            .get(&row.owner)
            .and_then(|cards| cards.get(row.depth as usize))
            != Some(&row.definition)
        {
            return Err(InvalidObservation);
        }
        let slot = Slot {
            owner: row.owner,
            zone: ZoneKind::Library,
            index: row.depth,
        };
        if slots.insert(row.handle, slot).is_some() {
            return Err(InvalidObservation);
        }
    }
    Ok(slots)
}
