//! Cost-root facts are inventory constraints, not sampled search worlds.
use std::collections::{BTreeMap, BTreeSet};

use super::{SemanticHiddenRights, SemanticReferenceGraph, SemanticRootHypothesis};
use crate::recipient::knowledge::PartialZoneInventory;
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::{CardPack, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

/// Payment admission retains unresolved inventory rather than asking a deck
/// sampler to turn it into an exact rules fact. Legacy hypothesis callers keep
/// their declared-world contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipientPaymentRoot {
    // One allocation per sampled root keeps the facts-only cost path small.
    Hypothesis(Box<SemanticRootHypothesis>),
    Facts(RecipientPaymentFacts),
}

/// Root-only permitted constraints. No hidden card gets an object identity or
/// a definition merely because its zone has a known cardinality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientPaymentFacts {
    libraries: BTreeMap<PlayerId, PartialZoneInventory>,
    hands: BTreeMap<PlayerId, PartialZoneInventory>,
    rights: BTreeMap<PlayerId, SemanticHiddenRights>,
}

impl RecipientPaymentFacts {
    /// Derive inventory from one containing view. This operation does not need
    /// starting lists, random seeds, complete library order or opponent faces.
    ///
    /// # Errors
    /// Rejects another pack, missing zone knowledge and contradictory rights.
    pub fn from_view(
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
    ) -> Result<Self, SimulationError> {
        graph.validate_topology()?;
        if graph.cardpack_hash != pack.canonical_hash()
            || rights
                .keys()
                .any(|id| !graph.players.iter().any(|player| player.id == *id))
        {
            return Err(SimulationError::InvalidObservation);
        }
        let mut facts = Self {
            libraries: BTreeMap::new(),
            hands: BTreeMap::new(),
            rights: rights.clone(),
        };
        for player in &graph.players {
            let right = rights.get(&player.id);
            facts.libraries.insert(
                player.id,
                library_inventory(graph, knowledge, player.id, right)?,
            );
            facts.hands.insert(
                player.id,
                hand_inventory(graph, knowledge, player.id, right)?,
            );
        }
        Ok(facts)
    }

    #[must_use]
    pub fn library(&self, player: PlayerId) -> Option<&PartialZoneInventory> {
        self.libraries.get(&player)
    }

    #[must_use]
    pub fn hand(&self, player: PlayerId) -> Option<&PartialZoneInventory> {
        self.hands.get(&player)
    }

    /// The existing concrete owner can consume these facts only when they
    /// force every definition and required position. Partial cost construction
    /// must consume the inventories themselves, not relax this conversion.
    ///
    /// # Errors
    /// Rejects incomplete inventories and unsupported retained identity links.
    pub fn complete_hypothesis(
        &self,
        graph: &SemanticReferenceGraph,
    ) -> Result<SemanticRootHypothesis, SimulationError> {
        validate_coverage(graph, true)?;
        let mut root = SemanticRootHypothesis {
            rights: self.rights.clone(),
            ..SemanticRootHypothesis::default()
        };
        for player in &graph.players {
            let library = self
                .library(player.id)
                .ok_or(SimulationError::InvalidObservation)?
                .complete_order()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let inventory = self
                .hand(player.id)
                .ok_or(SimulationError::InvalidObservation)?;
            let mut hand = visible_hand(graph, player.id);
            if hand.len() != inventory.count() as usize {
                if player.id == graph.viewer || !inventory.positions().is_empty() {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                // A forced unordered multiset does not disclose its faces or
                // assert a remembered definition's current physical identity.
                hand = inventory
                    .complete_members()
                    .ok_or(SimulationError::IncompleteKnowledge)?
                    .into_iter()
                    .flat_map(|(card, count)| std::iter::repeat_n(card, count as usize))
                    .collect();
            }
            if inventory
                .positions()
                .iter()
                .any(|(depth, card)| hand.get(*depth as usize) != Some(card))
            {
                return Err(SimulationError::InvalidObservation);
            }
            root.libraries.insert(player.id, library);
            root.hands.insert(player.id, hand);
        }
        Ok(root)
    }

    pub(super) fn materialized_hypothesis(
        &self,
        graph: &SemanticReferenceGraph,
    ) -> Result<SemanticRootHypothesis, SimulationError> {
        validate_coverage(graph, false)?;
        let mut root = SemanticRootHypothesis {
            rights: self.rights.clone(),
            ..SemanticRootHypothesis::default()
        };
        for player in &graph.players {
            let inventory = self
                .library(player.id)
                .ok_or(SimulationError::InvalidObservation)?;
            let library = if let Some(cards) = inventory.complete_order() {
                cards
            } else {
                // Physical witnesses represent permitted positions and known
                // members. The cost query domain keeps unknown depths open.
                let has_gap = inventory
                    .positions()
                    .keys()
                    .enumerate()
                    .any(|(rank, depth)| usize::try_from(*depth) != Ok(rank));
                if has_gap && graph.pending_draw_replacement.is_some() {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                let positioned = positioned_library_handles(graph, player.id);
                let mut witnesses = inventory.positions().values().copied().collect::<Vec<_>>();
                let mut seen = BTreeSet::new();
                for card in inspected_library(graph)
                    .iter()
                    .filter(|card| card.owner == player.id)
                {
                    if !seen.insert(card.handle) {
                        return Err(SimulationError::InvalidObservation);
                    }
                    if !positioned.contains(&card.handle) {
                        witnesses.push(card.definition);
                    }
                }
                let mut counts = BTreeMap::<CardDefId, u32>::new();
                for definition in &witnesses {
                    *counts.entry(*definition).or_default() += 1;
                }
                for (definition, required) in inventory.guaranteed_members() {
                    let present = counts.get(&definition).copied().unwrap_or_default();
                    let missing = usize::try_from(required.saturating_sub(present))
                        .map_err(|_| SimulationError::WorkBudget)?;
                    witnesses.extend(std::iter::repeat_n(definition, missing));
                }
                if witnesses.len() > inventory.count() as usize {
                    return Err(SimulationError::InvalidObservation);
                }
                witnesses
            };
            root.libraries.insert(player.id, library);
            root.hands.insert(player.id, visible_hand(graph, player.id));
        }
        Ok(root)
    }

    pub(super) fn has_unpositioned_member_identity(
        &self,
        graph: &SemanticReferenceGraph,
        owner: PlayerId,
    ) -> bool {
        if self
            .rights
            .get(&owner)
            .is_some_and(|rights| !rights.library_members.is_empty())
        {
            return true;
        }
        let positioned = positioned_library_handles(graph, owner);
        inspected_library(graph)
            .iter()
            .any(|card| card.owner == owner && !positioned.contains(&card.handle))
    }
}

fn library_inventory(
    graph: &SemanticReferenceGraph,
    knowledge: &RecipientKnowledge,
    player: PlayerId,
    right: Option<&SemanticHiddenRights>,
) -> Result<PartialZoneInventory, SimulationError> {
    let library = knowledge
        .library(player)
        .ok_or(SimulationError::InvalidObservation)?;
    let mut positions = library.record().positions.clone();
    for card in graph
        .visible_library
        .iter()
        .chain(&graph.prior_revealed_draws)
        .chain(&graph.revealed_draw)
        .filter(|card| card.owner == player)
    {
        insert_position(&mut positions, card.depth, card.definition)?;
    }
    let mut members = right
        .map(|right| right.library_members.clone())
        .unwrap_or_default();
    if let Some(right) = right {
        for (depth, card) in &right.library_positions {
            insert_position(&mut positions, *depth, *card)?;
            let count = members.entry(*card).or_default();
            *count = count
                .checked_add(1)
                .ok_or(SimulationError::InvalidObservation)?;
        }
    }
    let positioned = positioned_library_handles(graph, player);
    let mut observed = BTreeMap::<CardDefId, u32>::new();
    for definition in positions.values() {
        *observed.entry(*definition).or_default() += 1;
    }
    let mut seen = BTreeSet::new();
    for card in inspected_library(graph)
        .iter()
        .filter(|card| card.owner == player)
    {
        if !seen.insert(card.handle) {
            return Err(SimulationError::InvalidObservation);
        }
        if !positioned.contains(&card.handle) {
            *observed.entry(card.definition).or_default() += 1;
        }
    }
    for (definition, count) in observed {
        let floor = members.entry(definition).or_default();
        *floor = (*floor).max(count);
    }
    library
        .partial_inventory(&members, &positions)
        .map_err(|_| SimulationError::InvalidObservation)
}

fn inspected_library(graph: &SemanticReferenceGraph) -> &[crate::SemanticInspectedCard] {
    graph
        .pending_object_choice
        .as_ref()
        .map(|choice| choice.inspected.as_slice())
        .or_else(|| {
            graph
                .pending_object_group
                .as_ref()
                .map(|choice| choice.inspected.as_slice())
        })
        .unwrap_or(&[])
}

fn positioned_library_handles(
    graph: &SemanticReferenceGraph,
    owner: PlayerId,
) -> BTreeSet<crate::AnalysisHandle> {
    graph
        .visible_library
        .iter()
        .chain(&graph.prior_revealed_draws)
        .chain(&graph.revealed_draw)
        .filter(|card| card.owner == owner)
        .map(|card| card.handle)
        .collect()
}

fn hand_inventory(
    graph: &SemanticReferenceGraph,
    knowledge: &RecipientKnowledge,
    player: PlayerId,
    right: Option<&SemanticHiddenRights>,
) -> Result<PartialZoneInventory, SimulationError> {
    let hand = knowledge
        .hand(player)
        .ok_or(SimulationError::InvalidObservation)?;
    let visible = visible_hand(graph, player);
    if visible.len() > hand.record().count as usize
        || (player == graph.viewer && visible.len() != hand.record().count as usize)
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut members = right
        .map(|right| right.hand_members.clone())
        .unwrap_or_default();
    let mut counts = BTreeMap::new();
    for card in visible {
        *counts.entry(card).or_insert(0_u32) += 1;
    }
    for (card, count) in counts {
        let floor = members.entry(card).or_default();
        *floor = (*floor).max(count);
    }
    hand.partial_inventory(&members, &BTreeMap::new())
        .map_err(|_| SimulationError::InvalidObservation)
}

fn visible_hand(graph: &SemanticReferenceGraph, player: PlayerId) -> Vec<CardDefId> {
    if player == graph.viewer {
        graph
            .recipient_hand
            .iter()
            .map(|card| card.definition)
            .collect()
    } else {
        graph
            .visible_other_hands
            .iter()
            .filter(|card| card.owner == player)
            .map(|card| card.definition)
            .collect()
    }
}

fn validate_coverage(
    graph: &SemanticReferenceGraph,
    require_draw_links: bool,
) -> Result<(), SimulationError> {
    if require_draw_links && !graph.snapshots.is_empty() {
        return Err(SimulationError::UnsupportedProfile);
    }
    if require_draw_links
        && graph.rules_history.iter().any(|fact| {
            matches!(
                fact.kind,
                crate::state::HistoryFactKind::Drew { card: None, .. }
            )
        })
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    if require_draw_links && graph.has_opaque_row() {
        return Err(SimulationError::OpaqueCardIdentity);
    }
    Ok(())
}

fn insert_position(
    positions: &mut BTreeMap<u32, CardDefId>,
    depth: u32,
    card: CardDefId,
) -> Result<(), SimulationError> {
    if positions.insert(depth, card).is_some_and(|old| old != card) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

/// Cost-boundary reconstruction from permitted facts, with no hidden deck list.
/// This source cannot manufacture a complete play hypothesis from unknown cards.
pub struct RecipientPaymentFactsSource;

impl super::RecipientHypothesisSource for RecipientPaymentFactsSource {
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _seed: [u8; 32],
    ) -> Result<super::SemanticRootHypothesis, SimulationError> {
        RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)?.complete_hypothesis(graph)
    }

    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _seed: [u8; 32],
    ) -> Result<RecipientPaymentRoot, SimulationError> {
        RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(RecipientPaymentRoot::Facts)
    }
}
