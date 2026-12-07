//! One recipient's checkpoint: its knowledge, native reference graph and
//! current hidden rights, for the same recipient, content and participants.
//! A fresh checkpoint needs no earlier events, and search resumes from it
//! without the game it came from.
use std::collections::{BTreeMap, BTreeSet};

use super::{MagicEngine, RecipientStreamError};
use crate::recipient::ObservationCursor;
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::state::ZoneKind;
use crate::{
    RecipientHypothesisSource, SemanticHiddenRights, SemanticLocation, SemanticReferenceGraph,
    SemanticSearchRequest, SimulationAction, SimulationError,
};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

#[path = "recipient_checkpoint_library_inspection.rs"]
mod library_inspection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientCheckpointError {
    Graph(SimulationError),
    Knowledge(RecipientStreamError),
    /// The graph names another recipient than the knowledge's scope.
    Recipient,
    /// The graph is pinned to other content than the knowledge's scope.
    Content,
    /// The parts describe different participants.
    Players,
    /// A right that does not fit its zone, a zero count, or a right to the
    /// recipient's own hand, which policy already shows.
    Rights,
    /// The recipient's own remaining outside-game identities disagree with
    /// the public count or are not in canonical definition order.
    Inventory,
    /// The recipient's visible hand identities disagree with current hand
    /// knowledge or collide with another live graph identity.
    Hand,
    /// A temporary revealed library card lacks a distinct live identity or
    /// contradicts the recipient's current library knowledge.
    RevealedDraw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientCheckpoint {
    knowledge: RecipientKnowledge,
    graph: SemanticReferenceGraph,
    rights: BTreeMap<PlayerId, SemanticHiddenRights>,
    object_coin_receipt: Option<crate::AdmittedObjectCoinReceipt>,
    called_coin_receipt: Option<crate::AdmittedCalledCoinReceipt>,
    library_mill_receipt: Option<crate::AdmittedLibraryMillReceipt>,
    milled_selection_receipt: Option<crate::AdmittedMilledSelectionReceipt>,
}

impl RecipientCheckpoint {
    /// # Errors
    /// Rejects parts for different recipients, content or participants,
    /// and rights that do not fit the knowledge's zones.
    pub fn new(
        knowledge: RecipientKnowledge,
        graph: SemanticReferenceGraph,
        rights: BTreeMap<PlayerId, SemanticHiddenRights>,
    ) -> Result<Self, RecipientCheckpointError> {
        let scope = knowledge.cursor().record().scope;
        if graph.viewer != scope.recipient {
            return Err(RecipientCheckpointError::Recipient);
        }
        if graph.cardpack_hash != scope.content {
            return Err(RecipientCheckpointError::Content);
        }
        graph
            .validate_decision_control()
            .map_err(RecipientCheckpointError::Graph)?;
        if let Some(choice) = &graph.pending_object_choice
            && !choice.ordered_inspection.is_empty()
        {
            let inspected = choice
                .inspected
                .iter()
                .map(|card| card.handle)
                .collect::<BTreeSet<_>>();
            let ordered = choice
                .ordered_inspection
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            if choice.ordered_inspection.len() != inspected.len()
                || ordered != inspected
                || choice
                    .inspected
                    .iter()
                    .any(|card| card.owner != choice.inspected[0].owner)
            {
                return Err(RecipientCheckpointError::Graph(
                    SimulationError::InvalidObservation,
                ));
            }
        }
        let players = graph
            .players
            .iter()
            .map(|player| player.id)
            .collect::<Vec<_>>();
        if !knowledge
            .zones()
            .map(|(player, ..)| player)
            .eq(players.iter().copied())
            || !rights.keys().eq(players.iter())
        {
            return Err(RecipientCheckpointError::Players);
        }
        if graph.recipient_outside_game.len()
            != graph
                .players
                .iter()
                .find(|player| player.id == graph.viewer)
                .ok_or(RecipientCheckpointError::Players)?
                .outside_game as usize
            || !graph.recipient_outside_game.is_sorted()
        {
            return Err(RecipientCheckpointError::Inventory);
        }
        for (player, library, hand, _) in knowledge.zones() {
            let own = player == scope.recipient;
            if !fits(
                &rights[&player],
                library.record().count,
                hand.record().count,
                own,
            ) {
                return Err(RecipientCheckpointError::Rights);
            }
        }
        let hand = knowledge
            .hand(scope.recipient)
            .ok_or(RecipientCheckpointError::Hand)?;
        let mut counts = BTreeMap::new();
        let mut handles = BTreeSet::new();
        if graph
            .recipient_hand
            .windows(2)
            .any(|pair| pair[0].handle >= pair[1].handle)
        {
            return Err(RecipientCheckpointError::Hand);
        }
        for card in &graph.recipient_hand {
            if card.handle.0 == 0 || !handles.insert(card.handle) {
                return Err(RecipientCheckpointError::Hand);
            }
            *counts.entry(card.definition).or_insert(0_u32) += 1;
        }
        if u32::try_from(graph.recipient_hand.len()).ok() != Some(hand.record().count)
            || counts != hand.record().minimum
            || graph
                .battlefield
                .iter()
                .map(|row| row.handle)
                .chain(graph.stack.iter().map(|entry| entry.object))
                .chain(
                    graph
                        .zones
                        .iter()
                        .flat_map(|zone| zone.cards.iter().map(|row| row.handle)),
                )
                .any(|handle| handles.contains(&handle))
        {
            return Err(RecipientCheckpointError::Hand);
        }
        if graph
            .visible_other_hands
            .windows(2)
            .any(|pair| (pair[0].owner, pair[0].handle) >= (pair[1].owner, pair[1].handle))
        {
            return Err(RecipientCheckpointError::Hand);
        }
        let mut visible_counts = BTreeMap::<PlayerId, u32>::new();
        for card in &graph.visible_other_hands {
            let Some(hand) = knowledge.hand(card.owner) else {
                return Err(RecipientCheckpointError::Hand);
            };
            let count = visible_counts.entry(card.owner).or_default();
            *count = count.saturating_add(1);
            if card.owner == scope.recipient
                || *count > hand.record().count
                || card.handle.0 == 0
                || !handles.insert(card.handle)
                || graph
                    .battlefield
                    .iter()
                    .map(|row| row.handle)
                    .chain(graph.stack.iter().map(|entry| entry.object))
                    .chain(
                        graph
                            .zones
                            .iter()
                            .flat_map(|zone| zone.cards.iter().map(|row| row.handle)),
                    )
                    .any(|handle| handle == card.handle)
            {
                return Err(RecipientCheckpointError::Hand);
            }
        }
        if graph.prior_revealed_draws.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || graph.visible_library.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        {
            return Err(RecipientCheckpointError::RevealedDraw);
        }
        graph
            .validate_library_top_look_shape()
            .map_err(RecipientCheckpointError::Graph)?;
        let transient = library_inspection::permitted_positions(&graph);
        let mut revealed_positions = BTreeSet::new();
        for (card, durable) in graph
            .prior_revealed_draws
            .iter()
            .map(|card| (card, false))
            .chain(graph.revealed_draw.iter().map(|card| (card, false)))
            .chain(graph.visible_library.iter().map(|card| (card, true)))
        {
            let library = knowledge
                .library(card.owner)
                .ok_or(RecipientCheckpointError::RevealedDraw)?;
            if (!durable && !graph.pending)
                || card.handle.0 == 0
                || card.depth >= library.record().count
                || library
                    .record()
                    .positions
                    .get(&card.depth)
                    .is_some_and(|known| *known != card.definition)
                || (durable
                    && library.record().positions.get(&card.depth) != Some(&card.definition)
                    && !transient.contains(&(card.handle, card.owner, card.depth)))
                || !handles.insert(card.handle)
                || !revealed_positions.insert((card.owner, card.depth))
                || graph
                    .battlefield
                    .iter()
                    .map(|row| row.handle)
                    .chain(graph.stack.iter().map(|entry| entry.object))
                    .chain(
                        graph
                            .zones
                            .iter()
                            .flat_map(|zone| zone.cards.iter().map(|row| row.handle)),
                    )
                    .any(|handle| handle == card.handle)
            {
                return Err(RecipientCheckpointError::RevealedDraw);
            }
        }
        Ok(Self {
            knowledge,
            graph,
            rights,
            object_coin_receipt: None,
            called_coin_receipt: None,
            library_mill_receipt: None,
            milled_selection_receipt: None,
        })
    }

    #[must_use]
    pub const fn knowledge(&self) -> &RecipientKnowledge {
        &self.knowledge
    }

    #[must_use]
    pub const fn graph(&self) -> &SemanticReferenceGraph {
        &self.graph
    }

    #[must_use]
    pub const fn rights(&self) -> &BTreeMap<PlayerId, SemanticHiddenRights> {
        &self.rights
    }

    /// Retains trusted accumulated observations in this same graph. The
    /// replacement must cover every current observation and preserve scope.
    /// # Errors
    /// Rejects missing current evidence, scope or graph/knowledge disagreement.
    pub fn with_knowledge(
        self,
        knowledge: RecipientKnowledge,
    ) -> Result<Self, RecipientCheckpointError> {
        if !knowledge.covers(&self.knowledge) {
            return Err(RecipientCheckpointError::Knowledge(
                RecipientStreamError::UnsupportedDomain,
            ));
        }
        Self::new(knowledge, self.graph, self.rights)
    }

    pub(in crate::game) fn install_object_coin_receipt(
        &mut self,
        receipt: Option<crate::AdmittedObjectCoinReceipt>,
    ) {
        self.object_coin_receipt = receipt;
    }

    pub(in crate::game) fn install_called_coin_receipt(
        &mut self,
        receipt: Option<crate::AdmittedCalledCoinReceipt>,
    ) {
        self.called_coin_receipt = receipt;
    }

    pub(in crate::game) fn install_library_mill_receipt(
        &mut self,
        receipt: Option<crate::AdmittedLibraryMillReceipt>,
    ) {
        self.library_mill_receipt = receipt;
    }

    pub(in crate::game) fn install_milled_selection_receipt(
        &mut self,
        receipt: Option<crate::AdmittedMilledSelectionReceipt>,
    ) {
        self.milled_selection_receipt = receipt;
    }

    /// A search over this checkpoint's worlds.
    #[must_use]
    pub fn search_request<'a>(
        &'a self,
        hypothesis_source: &'a dyn RecipientHypothesisSource,
        prefix: &'a [SimulationAction],
        worlds: usize,
        seed: [u8; 32],
    ) -> SemanticSearchRequest<'a> {
        SemanticSearchRequest {
            graph: &self.graph,
            object_coin_receipt: self.object_coin_receipt.as_ref(),
            called_coin_receipt: self.called_coin_receipt.as_ref(),
            library_mill_receipt: self.library_mill_receipt,
            milled_selection_receipt: self.milled_selection_receipt.as_ref(),
            knowledge: &self.knowledge,
            rights: &self.rights,
            hypothesis_source,
            prefix,
            worlds,
            seed,
            objective: None,
            decision_horizon: false,
            memo: None,
            quick_order: false,
        }
    }
}

/// Whether rights fit a library of `library` cards and a hand of `hand`.
/// Positions count from the top, starting at zero.
fn fits(rights: &SemanticHiddenRights, library: u32, hand: u32, own: bool) -> bool {
    let total = |members: &BTreeMap<CardDefId, u32>| {
        members.values().try_fold(0_u32, |total, count| {
            (*count != 0).then(|| total.checked_add(*count)).flatten()
        })
    };
    let (Some(members), Some(held)) = (total(&rights.library_members), total(&rights.hand_members))
    else {
        return false;
    };
    let positioned = u32::try_from(rights.library_positions.len()).unwrap_or(u32::MAX);
    rights
        .library_positions
        .keys()
        .all(|position| *position < library)
        && positioned
            .checked_add(members)
            .is_some_and(|known| known <= library)
        && held <= hand
        && !(own && held > 0)
}

impl MagicEngine {
    /// A fresh checkpoint for `viewer` at the stream position `cursor` names:
    /// the fresh knowledge export, the reference graph and current rights.
    /// # Errors
    /// Rejects what the knowledge export or the graph rejects, and a cursor
    /// scoped to another recipient or other content.
    pub fn recipient_checkpoint(
        &self,
        viewer: PlayerId,
        cursor: ObservationCursor,
        location: impl FnMut(PlayerId, ZoneKind) -> Option<SemanticLocation>,
    ) -> Result<RecipientCheckpoint, RecipientCheckpointError> {
        RecipientCheckpoint::new(
            self.recipient_knowledge_export(viewer, cursor, location)
                .map_err(RecipientCheckpointError::Knowledge)?,
            self.semantic_reference_graph(viewer)
                .map_err(RecipientCheckpointError::Graph)?,
            self.recipient_hidden_rights(viewer)
                .map_err(RecipientCheckpointError::Knowledge)?,
        )
    }
}
