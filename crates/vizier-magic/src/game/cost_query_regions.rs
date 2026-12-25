//! Ephemeral cost-query regions. Unknown slots have no native object/definition.
//! The private payment owner must keep these inputs out of search/checkpoints.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::evaluator::RegionObjectKnowledge;
use super::{MagicEngine, SimulationError};
use crate::state::{
    CardComponentId, FlowAddress, FlowContext, ObjectLocation, ObjectReference, ZoneKind,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[path = "cost_query_library_cast.rs"]
pub(in crate::game) mod library_cast;

#[derive(Debug, Clone)]
pub(in crate::game) struct CostQueryRegions {
    session: MatchId,
    address: FlowAddress,
    regions: BTreeMap<ObjectLocation, PartialRegion>,
    /// Unknown outside-game cards have a count, never a component or face.
    outside_unobserved: BTreeMap<PlayerId, u32>,
    unlinked_sources: BTreeSet<ObjectId>,
    witness_components: BTreeSet<CardComponentId>,
    /// The public opaque occurrence may be queried, but cannot be revealed or moved.
    opaque_objects: BTreeMap<ObjectId, crate::state::FaceState>,
}

#[derive(Debug, Clone)]
struct PartialRegion {
    unobserved: u32,
    positions: BTreeMap<u32, ObjectReference>,
    // Library order changes require new position evidence. Hand additions and
    // departures can update cardinality from their observed native objects.
    library: Option<Vec<ObjectId>>,
}

impl MagicEngine {
    pub(in crate::game) fn validate_cost_query_regions(&self) -> Result<(), SimulationError> {
        let Some(domain) = self.cost_query_regions.as_deref() else {
            return Ok(());
        };
        for (id, face) in &domain.opaque_objects {
            let card = self
                .state
                .objects()
                .get(*id)
                .and_then(|object| object.representation.card_like())
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if !matches!(card.substrate, crate::state::CardSubstrate::Opaque { .. })
                || &card.face != face
                || card.copy.is_some()
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
        }
        let context = self
            .state
            .active_flow_context()
            .map_err(|_| SimulationError::InvalidObservation)?;
        if !domain.matches(self.match_id(), context.address()) {
            return Err(SimulationError::IncompleteKnowledge);
        }
        for location in domain.regions.keys() {
            domain
                .count(self.match_id(), context, *location)
                .ok_or(SimulationError::IncompleteKnowledge)?;
        }
        for (player, unobserved) in &domain.outside_unobserved {
            let known = self
                .active_game()
                .players
                .get(player)
                .ok_or(SimulationError::InvalidObservation)?
                .outside_game
                .iter()
                .filter(|component| !domain.excludes_outside(**component))
                .count();
            u32::try_from(known)
                .ok()
                .and_then(|count| count.checked_add(*unobserved))
                .ok_or(SimulationError::IncompleteKnowledge)?;
        }
        Ok(())
    }

    /// The number of cards of a library whose cards a payment preview does
    /// not know. `None` is a library that holds all of its cards here. The
    /// outer `None` is a domain that no longer holds.
    #[expect(
        clippy::option_option,
        reason = "a lost domain differs from a library that holds its cards"
    )]
    pub(in crate::game) fn cost_query_hidden_library(
        &self,
        player: PlayerId,
    ) -> Option<Option<u32>> {
        let location = self.location(ZoneKind::Library, Some(player));
        let Some(domain) = self
            .cost_query_regions
            .as_deref()
            .filter(|domain| domain.has(location))
        else {
            return Some(None);
        };
        let context = self.state.active_flow_context().ok()?;
        domain.count(self.match_id(), context, location).map(Some)
    }

    pub(in crate::game) fn apply_cost_query_counts(
        &self,
        view: &mut crate::MagicView,
    ) -> Result<(), SimulationError> {
        let Some(domain) = self.cost_query_regions.as_deref() else {
            return Ok(());
        };
        let context = self
            .state
            .active_flow_context()
            .map_err(|_| SimulationError::InvalidObservation)?;
        for player in &mut view.players {
            player.hand_size = domain
                .count(
                    self.match_id(),
                    context,
                    self.location(ZoneKind::Hand, Some(player.id)),
                )
                .ok_or(SimulationError::IncompleteKnowledge)?;
            player.library_size = domain
                .count(
                    self.match_id(),
                    context,
                    self.location(ZoneKind::Library, Some(player.id)),
                )
                .ok_or(SimulationError::IncompleteKnowledge)?;
        }
        for zone in &mut view.zones {
            zone.count = domain
                .count(
                    self.match_id(),
                    context,
                    self.location(zone.kind, zone.owner),
                )
                .ok_or(SimulationError::IncompleteKnowledge)?;
        }
        Ok(())
    }

    pub(in crate::game) fn install_cost_query_regions(
        &mut self,
        regions: BTreeMap<ObjectLocation, RegionObjectKnowledge>,
    ) -> Result<(), SimulationError> {
        let context = self
            .state
            .active_flow_context()
            .map_err(|_| SimulationError::InvalidObservation)?;
        let mut partial = BTreeMap::new();
        for (location, knowledge) in regions {
            let region = context
                .instance()
                .regions
                .get(location.region)
                .ok_or(SimulationError::InvalidObservation)?;
            if location.container.is_some()
                || !matches!(region.kind, ZoneKind::Library | ZoneKind::Hand)
            {
                return Err(SimulationError::InvalidObservation);
            }
            let objects = context
                .objects_in(location)
                .ok_or(SimulationError::InvalidObservation)?;
            let references = objects
                .iter()
                .copied()
                .map(ObjectReference::Live)
                .collect::<Vec<_>>();
            let count = knowledge
                .count()
                .ok_or(SimulationError::InvalidObservation)?;
            let unobserved = count
                .checked_sub(u32::try_from(objects.len()).map_err(|_| SimulationError::WorkBudget)?)
                .ok_or(SimulationError::InvalidObservation)?;
            if knowledge
                .observed_members()
                .into_iter()
                .collect::<BTreeSet<_>>()
                != references.iter().cloned().collect()
            {
                return Err(SimulationError::InvalidObservation);
            }
            if let Some(ordered) = knowledge.clone().into_members() {
                if ordered != references {
                    return Err(SimulationError::InvalidObservation);
                }
                continue;
            }
            partial.insert(
                location,
                PartialRegion {
                    unobserved,
                    positions: knowledge.positions(),
                    library: (region.kind == ZoneKind::Library).then(|| objects.to_vec()),
                },
            );
        }
        let domain = CostQueryRegions {
            session: self.match_id(),
            address: context.address(),
            regions: partial,
            opaque_objects: opaque_objects(&self.state),
            outside_unobserved: self
                .cost_query_regions
                .as_deref()
                .filter(|domain| domain.matches(self.match_id(), context.address()))
                .map(|domain| domain.outside_unobserved.clone())
                .unwrap_or_default(),
            unlinked_sources: self
                .cost_query_regions
                .as_deref()
                .filter(|domain| domain.matches(self.match_id(), context.address()))
                .map(|domain| domain.unlinked_sources.clone())
                .unwrap_or_default(),
            witness_components: self
                .cost_query_regions
                .as_deref()
                .filter(|domain| domain.matches(self.match_id(), context.address()))
                .map(|domain| domain.witness_components.clone())
                .unwrap_or_default(),
        };
        self.cost_query_regions = (!domain.regions.is_empty()
            || !domain.unlinked_sources.is_empty()
            || !domain.outside_unobserved.is_empty()
            || !domain.opaque_objects.is_empty())
        .then(|| Arc::new(domain));
        // Payment memo entries belong to their query facts as well as the
        // materialized state. No answer from the previous domain may survive.
        crate::state::forget_derived(&self.state);
        Ok(())
    }

    pub(in crate::game) fn install_cost_outside_game_counts(
        &mut self,
        counts: BTreeMap<PlayerId, u32>,
    ) -> Result<(), SimulationError> {
        let mut domain = self
            .cost_query_regions
            .as_deref()
            .cloned()
            .unwrap_or_else(|| CostQueryRegions {
                session: self.match_id(),
                address: self.state.active_flow_address(),
                regions: BTreeMap::new(),
                outside_unobserved: BTreeMap::new(),
                unlinked_sources: BTreeSet::new(),
                witness_components: BTreeSet::new(),
                opaque_objects: opaque_objects(&self.state),
            });
        if !domain.matches(self.match_id(), self.state.active_flow_address()) {
            return Err(SimulationError::InvalidObservation);
        }
        let mut unobserved = BTreeMap::new();
        for (player, count) in counts {
            let known = self
                .active_game()
                .players
                .get(&player)
                .ok_or(SimulationError::InvalidObservation)?
                .outside_game
                .iter()
                .filter(|component| !domain.excludes_outside(**component))
                .count();
            let missing = count
                .checked_sub(u32::try_from(known).map_err(|_| SimulationError::WorkBudget)?)
                .ok_or(SimulationError::InvalidObservation)?;
            if missing != 0 {
                unobserved.insert(player, missing);
            }
        }
        domain.outside_unobserved = unobserved;
        self.cost_query_regions = Some(Arc::new(domain));
        crate::state::forget_derived(&self.state);
        Ok(())
    }

    pub(in crate::game) fn install_cost_unlinked_sources(
        &mut self,
        sources: BTreeSet<ObjectId>,
    ) -> Result<(), SimulationError> {
        let query = self.rules_query();
        let mut components = BTreeSet::new();
        for object in &sources {
            let known = self
                .state
                .last_known
                .latest_for(*object)
                .and_then(|id| query.last_known(id))
                .ok_or(SimulationError::InvalidObservation)?;
            if query.object(*object).is_some()
                || known.object.game != query.address().game
                || query
                    .current_reference(&ObjectReference::LastKnown(known.id))
                    .is_some()
            {
                return Err(SimulationError::InvalidObservation);
            }
            components.extend(
                known
                    .object
                    .representation
                    .card_like()
                    .map_or(&[][..], |card| card.components())
                    .iter()
                    .copied(),
            );
        }
        if sources.is_empty() && self.cost_query_regions.is_none() {
            return Ok(());
        }
        let mut domain = self
            .cost_query_regions
            .as_deref()
            .cloned()
            .unwrap_or_else(|| CostQueryRegions {
                session: self.match_id(),
                address: self.state.active_flow_address(),
                regions: BTreeMap::new(),
                outside_unobserved: BTreeMap::new(),
                unlinked_sources: BTreeSet::new(),
                witness_components: BTreeSet::new(),
                opaque_objects: opaque_objects(&self.state),
            });
        if !domain.matches(self.match_id(), self.state.active_flow_address()) {
            return Err(SimulationError::InvalidObservation);
        }
        domain.unlinked_sources = sources;
        domain.witness_components = components;
        self.cost_query_regions = Some(Arc::new(domain));
        crate::state::forget_derived(&self.state);
        Ok(())
    }
}

impl CostQueryRegions {
    /// A compact cost root cannot publish an invented order for inspected
    /// members or a witness at a different depth from its permitted position.
    pub(in crate::game) fn has_compacted_library_positions(&self) -> bool {
        self.regions.values().any(|region| {
            region.library.as_ref().is_some_and(|library| {
                library.len() != region.positions.len()
                    || region.positions.iter().any(|(depth, reference)| {
                        let ObjectReference::Live(object) = reference else {
                            return true;
                        };
                        library
                            .iter()
                            .rev()
                            .position(|candidate| candidate == object)
                            .and_then(|rank| u32::try_from(rank).ok())
                            != Some(*depth)
                    })
            })
        })
    }

    pub(in crate::game) fn matches(&self, session: MatchId, address: FlowAddress) -> bool {
        session == self.session && address == self.address
    }

    pub(in crate::game) fn has(&self, location: ObjectLocation) -> bool {
        self.regions.contains_key(&location)
    }

    pub(in crate::game) fn is_unlinked(&self, object: ObjectId) -> bool {
        self.unlinked_sources.contains(&object)
    }

    pub(in crate::game) fn excludes_outside(&self, component: CardComponentId) -> bool {
        self.witness_components.contains(&component)
    }

    pub(in crate::game) fn outside_unobserved(&self, player: PlayerId) -> u32 {
        self.outside_unobserved.get(&player).copied().unwrap_or(0)
    }

    pub(in crate::game) fn count(
        &self,
        session: MatchId,
        context: FlowContext<'_>,
        location: ObjectLocation,
    ) -> Option<u32> {
        if !self.matches(session, context.address()) {
            return None;
        }
        let objects = context.objects_in(location)?;
        let Some(partial) = self.regions.get(&location) else {
            return u32::try_from(objects.len()).ok();
        };
        // A cost can put a card on top of the library. The order below it
        // is unchanged, so the unobserved count still holds.
        if partial
            .library
            .as_ref()
            .is_some_and(|original| !objects.starts_with(original))
        {
            return None;
        }
        partial
            .unobserved
            .checked_add(u32::try_from(objects.len()).ok()?)
    }

    pub(in crate::game) fn objects(
        &self,
        session: MatchId,
        context: FlowContext<'_>,
        location: ObjectLocation,
    ) -> Option<RegionObjectKnowledge> {
        let count = self.count(session, context, location)?;
        let objects = context.objects_in(location)?;
        let Some(partial) = self.regions.get(&location) else {
            return Some(RegionObjectKnowledge::complete(
                objects.iter().copied().map(ObjectReference::Live).collect(),
            ));
        };
        // Each card put on top moves the known positions one card down.
        let added = partial.library.as_ref().map_or(Some(0), |original| {
            u32::try_from(objects.len().checked_sub(original.len())?).ok()
        })?;
        RegionObjectKnowledge::partial(
            count,
            objects.iter().copied().map(ObjectReference::Live).collect(),
            partial
                .positions
                .iter()
                .map(|(depth, reference)| Some((depth.checked_add(added)?, reference.clone())))
                .collect::<Option<_>>()?,
        )
    }

    pub(in crate::game) fn incomplete_order(
        &self,
        session: MatchId,
        address: FlowAddress,
        location: ObjectLocation,
    ) -> bool {
        session != self.session || address != self.address || self.regions.contains_key(&location)
    }
}

#[cfg(test)]
#[path = "cost_query_regions_tests.rs"]
mod tests;

/// Durable records must not erase the identity-free cost-query contract.
pub(super) fn contains_opaque(state: &crate::state::MagicState) -> bool {
    state
        .objects()
        .iter()
        .map(|(_, object)| object)
        .chain(state.last_known.values().iter().map(|known| &known.object))
        .any(|object| {
            object.representation.card_like().is_some_and(|card| {
                matches!(card.substrate, crate::state::CardSubstrate::Opaque { .. })
            })
        })
}

fn opaque_objects(state: &crate::state::MagicState) -> BTreeMap<ObjectId, crate::state::FaceState> {
    state
        .objects()
        .iter()
        .filter_map(|(id, object)| {
            let card = object.representation.card_like()?;
            matches!(card.substrate, crate::state::CardSubstrate::Opaque { .. })
                .then(|| (id, card.face.clone()))
        })
        .collect()
}
