//! Samples the hidden zones a reference graph leaves open, consistently with
//! the recipient's knowledge and each player's decklist. The sample is a
//! hypothesis for an independent root, drawn from a stream separate from any
//! game's RNG.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[path = "semantic_allocation_count.rs"]
mod allocation_count;
#[path = "semantic_hypothesis_draws.rs"]
mod draws;
#[path = "semantic_hidden_allocation.rs"]
mod hidden_allocation;
#[path = "semantic_hypothesis_successors.rs"]
mod successors;

use super::{
    SemanticHiddenRights, SemanticObjectState, SemanticReferenceGraph, SemanticRootHypothesis,
};
use crate::recipient::knowledge::ZoneKnowledge;
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::{AnalysisHandle, CardPack, SemanticRowRepresentation, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::{DeterministicRng, PlayerId};

/// Deals rejected by the knowledge component before a player's sample fails.
const MAX_SAMPLE_ATTEMPTS: usize = 64;

/// Tests a proposed current physical hidden inventory against joint zone
/// components and current rights. This consumes only root work, no randomness.
/// The caller must establish inventory provenance and historical movement
/// correlations; this is not complete history or starting-deck inference.
/// Contradictory candidates return false, exhaustion stays an error.
/// # Errors
/// Rejects capacity and bounded-work exhaustion without weakening evidence.
pub fn hidden_zone_allocation_support(
    pool: &BTreeMap<CardDefId, u32>,
    library: &ZoneKnowledge,
    hand: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
    work: &mut u32,
) -> Result<bool, SimulationError> {
    hidden_allocation::hidden_zone_allocation_support(pool, library, hand, rights, work)
}

/// One complete root hypothesis, drawn only from facts permitted to the
/// recipient. This runs once per sampled world, never in a rollout node.
/// A sampled deck composition is not an observed decklist.
pub trait RecipientHypothesisSource {
    /// Draw a root consistent with the recipient's public graph, knowledge,
    /// hidden rights and independently seeded search world.
    ///
    /// # Errors
    /// Rejects when those facts cannot be covered by a permitted composition.
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<SemanticRootHypothesis, SimulationError>;

    /// Admit a cost root without requiring a sampled world. Facts-only sources
    /// override this port; existing search sources retain their explicit world.
    ///
    /// # Errors
    /// Rejects contradictory facts or the source's declared-world constraints.
    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<crate::RecipientPaymentRoot, SimulationError> {
        self.sample_root(pack, graph, knowledge, rights, seed)
            .map(Box::new)
            .map(crate::RecipientPaymentRoot::Hypothesis)
    }
}

/// An explicitly disclosed composition is itself a source. The legacy
/// exact-list path still deals hidden zones without copying the decklists.
impl RecipientHypothesisSource for BTreeMap<PlayerId, Vec<CardDefId>> {
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<SemanticRootHypothesis, SimulationError> {
        sample_root_hypothesis(pack, graph, knowledge, rights, self, seed)
    }
}

/// Necessary card-identity constraints on a recipient root. Public physical
/// cards are not necessarily from the starting main deck: an outside-game
/// card may enter a hidden hand and later become public without disclosing
/// that origin. Do not subtract `public_physical` from a candidate main deck
/// until recipient-permitted provenance establishes it. Hidden-zone minimums
/// may also include introduced cards. Within each hidden zone, remembered
/// membership, rights and the own hand may describe the same copies, so their
/// per-card bounds are merged rather than added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipientCardConstraints {
    pub public_physical: BTreeMap<PlayerId, BTreeMap<CardDefId, u32>>,
    pub library: BTreeMap<PlayerId, BTreeMap<CardDefId, u32>>,
    pub hand: BTreeMap<PlayerId, BTreeMap<CardDefId, u32>>,
    /// Known setup copies may satisfy these bounds without belonging to a deck.
    pub scenario: BTreeMap<PlayerId, BTreeMap<CardDefId, u32>>,
    /// Concealed-zone bounds can be met by public named creation.
    pub named_conjured: BTreeMap<PlayerId, BTreeMap<CardDefId, u32>>,
}

impl RecipientCardConstraints {
    /// A lower bound on non-scenario physical copies for one owner. The three
    /// locations are disjoint; rights and remembered membership within each
    /// hidden zone were already merged before these bounds were stored.
    /// Outside-game introductions can still satisfy the bound, so it does not
    /// by itself attribute a copy to the starting main or sideboard.
    ///
    /// # Errors
    /// Rejects a count that cannot fit the bounded card multiplicity type.
    pub fn necessary_copies(
        &self,
        player: PlayerId,
    ) -> Result<BTreeMap<CardDefId, u32>, SimulationError> {
        let mut copies = BTreeMap::new();
        for zone in [&self.library, &self.hand] {
            if let Some(cards) = zone.get(&player) {
                for (card, count) in cards {
                    add_copies(&mut copies, *card, *count)?;
                }
            }
        }
        subtract_copies(&mut copies, self.named_conjured.get(&player));
        if let Some(cards) = self.public_physical.get(&player) {
            for (card, count) in cards {
                add_copies(&mut copies, *card, *count)?;
            }
        }
        subtract_copies(&mut copies, self.scenario.get(&player));
        Ok(copies)
    }
}

/// Extract constraints from only the recipient's graph, knowledge and rights.
///
/// # Errors
/// Rejects missing zone knowledge and overflowing or contradictory bounds.
pub fn recipient_card_constraints(
    graph: &SemanticReferenceGraph,
    knowledge: &RecipientKnowledge,
    rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
) -> Result<RecipientCardConstraints, SimulationError> {
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .collect::<Vec<_>>();
    let mut constraints = RecipientCardConstraints::default();
    for fact in &graph.named_conjured_cards {
        add_copies(
            constraints.named_conjured.entry(fact.owner).or_default(),
            fact.definition,
            crate::game::analysis::semantic_named_conjure::count(fact),
        )?;
    }
    for player in &graph.players {
        let mut copies = BTreeMap::new();
        for row in rows
            .iter()
            .filter(|row| row.owner == player.id && is_physical(row))
        {
            if let Some(card) = row.representation.card_definition() {
                add_copies(&mut copies, card, 1)?;
            }
        }
        let library = knowledge
            .library(player.id)
            .ok_or(SimulationError::InvalidObservation)?;
        let library = pin_revealed(graph, player.id, library)?;
        let hand = knowledge
            .hand(player.id)
            .ok_or(SimulationError::InvalidObservation)?;
        let hand = pin_visible_hand(graph, player.id, hand)?;
        let right = current_rights(graph, player.id, rights.get(&player.id))?;
        let mut library_rights = right.library_members;
        for card in right.library_positions.values() {
            add_copies(&mut library_rights, *card, 1)?;
        }
        let mut hand_rights = right.hand_members;
        if player.id == graph.viewer {
            let mut visible = BTreeMap::new();
            for card in &graph.recipient_hand {
                add_copies(&mut visible, card.definition, 1)?;
            }
            merge_max(&mut hand_rights, &visible);
        }
        merge_max(&mut library_rights, &guaranteed_members(&library)?);
        merge_max(&mut hand_rights, &guaranteed_members(&hand)?);
        if total_copies(&library_rights)? > library.record().count
            || total_copies(&hand_rights)? > hand.record().count
        {
            return Err(SimulationError::InvalidObservation);
        }
        constraints.public_physical.insert(player.id, copies);
        constraints.library.insert(player.id, library_rights);
        constraints.hand.insert(player.id, hand_rights);
        let mut scenario = BTreeMap::new();
        for card in graph
            .scenario_cards
            .iter()
            .filter(|card| card.owner == player.id)
        {
            add_copies(&mut scenario, card.definition, 1)?;
        }
        constraints.scenario.insert(player.id, scenario);
    }
    Ok(constraints)
}

fn subtract_copies(
    copies: &mut BTreeMap<CardDefId, u32>,
    extras: Option<&BTreeMap<CardDefId, u32>>,
) {
    for (card, count) in extras.into_iter().flatten() {
        if let std::collections::btree_map::Entry::Occupied(mut entry) = copies.entry(*card) {
            let remaining = entry.get().saturating_sub(*count);
            if remaining == 0 {
                entry.remove();
            } else {
                *entry.get_mut() = remaining;
            }
        }
    }
}

fn add_copies(
    copies: &mut BTreeMap<CardDefId, u32>,
    card: CardDefId,
    count: u32,
) -> Result<(), SimulationError> {
    let entry = copies.entry(card).or_default();
    *entry = entry
        .checked_add(count)
        .ok_or(SimulationError::WorkBudget)?;
    Ok(())
}

fn merge_max(into: &mut BTreeMap<CardDefId, u32>, other: &BTreeMap<CardDefId, u32>) {
    for (card, count) in other {
        let entry = into.entry(*card).or_default();
        *entry = (*entry).max(*count);
    }
}

fn total_copies(copies: &BTreeMap<CardDefId, u32>) -> Result<u32, SimulationError> {
    copies.values().try_fold(0_u32, |total, count| {
        total.checked_add(*count).ok_or(SimulationError::WorkBudget)
    })
}

/// Per-card floors share the withdrawal allowance. The dealer retains the
/// stronger joint missing-copy bound when sampling the whole allocation.
fn guaranteed_members(zone: &ZoneKnowledge) -> Result<BTreeMap<CardDefId, u32>, SimulationError> {
    zone.partial_inventory(&BTreeMap::new(), &BTreeMap::new())
        .map(|inventory| inventory.guaranteed_members())
        .map_err(|_| SimulationError::InvalidObservation)
}

/// Draws a hypothesis for `MagicEngine::from_semantic_graph`. Each player's
/// hidden cards come from the candidate deck composition plus disclosed
/// scenario copies, less the public physical cards the graph shows them
/// owning. Known positions stay put; remembered membership may be missing only
/// within each zone's shared undisclosed-withdrawal allowance. Hidden zones are
/// conditionally uniform given the candidate composition and opaque assignment.
/// Every deal is checked against the knowledge.
/// Every deal also holds each hidden card in `rights`, which the root grants
/// the recipient. Retained snapshots match distinct current cards under
/// their known definition or opaque rule profile, including cards still
/// individually visible in a hand and sampled hidden cards. Hidden links
/// belong only to the root hypothesis, never the recipient graph.
///
/// # Errors
/// Rejects missing players, decklists that do not cover the graph and the
/// knowledge's counts, and knowledge no deal satisfies within the attempt
/// bound. Opaque public cards consume decklist slots only when their public
/// profile permits the assigned definition.
/// Exact allocation counting returns `WorkBudget` on bounded-work exhaustion.
pub fn sample_root_hypothesis(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
    knowledge: &RecipientKnowledge,
    rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
    decklists: &BTreeMap<PlayerId, Vec<CardDefId>>,
    seed: [u8; 32],
) -> Result<SemanticRootHypothesis, SimulationError> {
    use SimulationError as Error;
    if graph.cardpack_hash != pack.canonical_hash() {
        return Err(Error::InvalidObservation);
    }
    graph.validate_named_conjure(pack)?;
    let mut rng = DeterministicRng::new_domain(b"vizier-semantic-hypothesis-v2", &[], seed, 0);
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .collect::<Vec<&SemanticObjectState<AnalysisHandle>>>();
    let mut hypothesis = SemanticRootHypothesis {
        concealed_group_seed: Some(seed),
        ..Default::default()
    };
    for player in &graph.players {
        let id = player.id;
        let mut pool = BTreeMap::<CardDefId, u32>::new();
        for card in decklists.get(&id).ok_or(Error::InvalidObservation)? {
            *pool.entry(*card).or_default() += 1;
        }
        for card in graph.scenario_cards.iter().filter(|card| card.owner == id) {
            add_copies(&mut pool, card.definition, 1)?;
        }
        for fact in graph
            .named_conjured_cards
            .iter()
            .filter(|fact| fact.owner == id)
        {
            add_copies(
                &mut pool,
                fact.definition,
                crate::game::analysis::semantic_named_conjure::count(fact),
            )?;
        }
        // The supplied list is the candidate non-scenario in-game physical
        // composition. A caller that knows an outside-game card entered play
        // includes that copy here; this sampler does not infer its provenance.
        for row in rows.iter().filter(|row| {
            row.owner == id && is_physical(row) && row.representation.known().is_some()
        }) {
            let card = row
                .representation
                .card_definition()
                .ok_or(Error::IncompleteKnowledge)?;
            if !take(&mut pool, card) {
                return Err(Error::InvalidObservation);
            }
        }
        let library = knowledge.library(id).ok_or(Error::InvalidObservation)?;
        let library = pin_revealed(graph, id, library)?;
        let hand = knowledge.hand(id).ok_or(Error::InvalidObservation)?;
        let hand = pin_visible_hand(graph, id, hand)?;
        let opaque = rows
            .iter()
            .copied()
            .filter(|row| {
                row.owner == id
                    && matches!(
                        &row.representation,
                        SemanticRowRepresentation::OpaqueFaceDown(_)
                    )
            })
            .collect::<Vec<_>>();
        let hidden = u64::from(library.record().count) + u64::from(hand.record().count);
        if pool.values().map(|count| u64::from(*count)).sum::<u64>()
            != hidden + u64::try_from(opaque.len()).map_err(|_| Error::WorkBudget)?
        {
            return Err(Error::InvalidObservation);
        }
        let eligible = opaque
            .iter()
            .map(|row| {
                let SemanticRowRepresentation::OpaqueFaceDown(profile) = &row.representation else {
                    return BTreeSet::new();
                };
                pool.iter()
                    .filter_map(|(card, count)| {
                        (*count > 0 && profile.permits_card(pack, *card)).then_some(*card)
                    })
                    .collect::<BTreeSet<_>>()
            })
            .collect::<Vec<_>>();
        if eligible.iter().any(BTreeSet::is_empty) {
            return Err(Error::InvalidObservation);
        }
        let right = rights.get(&id).cloned().unwrap_or_default();
        let allocation_rights = current_rights(graph, id, Some(&right))?;
        let top = library_top::eligible(pack, graph, id, &pool)?;
        let allocation = draw_allocation(
            &pool,
            &opaque,
            &eligible,
            AllocationLibrary {
                knowledge: &library,
                top: top.as_ref(),
            },
            &hand,
            &allocation_rights,
            &mut rng,
        )?;
        let (cards, mut held) = (allocation.library, allocation.hand);
        if id == graph.viewer {
            let visible = graph
                .recipient_hand
                .iter()
                .map(|card| card.definition)
                .collect::<Vec<_>>();
            let mut sorted_visible = visible.clone();
            sorted_visible.sort();
            held.sort();
            if sorted_visible != held {
                return Err(Error::InvalidObservation);
            }
            held = visible;
        } else if graph
            .visible_other_hands
            .iter()
            .any(|card| card.owner == id)
        {
            let mut ordered = Vec::new();
            for card in graph
                .visible_other_hands
                .iter()
                .filter(|card| card.owner == id)
            {
                let index = held
                    .iter()
                    .position(|definition| *definition == card.definition)
                    .ok_or(Error::InvalidObservation)?;
                ordered.push(held.remove(index));
            }
            ordered.extend(held);
            held = ordered;
        }
        // Reordering a displayed hand must not discard a separately known
        // position. The initial deal was valid, but its presentation order
        // can change that fact.
        if !hand.permits_order(&held) {
            return Err(Error::InvalidObservation);
        }
        hypothesis.rights.insert(id, right);
        hypothesis.opaque_cards.extend(allocation.opaque);
        hypothesis.libraries.insert(id, cards);
        hypothesis.hands.insert(id, held);
    }
    successors::sample(pack, graph, &mut hypothesis, &mut rng)?;
    hypothesis.drawn_hand_slots = draws::sample(graph, &hypothesis.hands, seed)?;
    Ok(hypothesis)
}

/// Current display facts are not defeasible historical membership. Keep them
/// hard for allocation without turning temporary inspection into a new grant.
fn current_rights(
    graph: &SemanticReferenceGraph,
    owner: PlayerId,
    rights: Option<&SemanticHiddenRights>,
) -> Result<SemanticHiddenRights, SimulationError> {
    let mut hard = rights.cloned().unwrap_or_default();
    let mut held = BTreeMap::new();
    for card in graph
        .visible_other_hands
        .iter()
        .filter(|card| card.owner == owner)
    {
        add_copies(&mut held, card.definition, 1)?;
    }
    if owner == graph.viewer {
        for card in &graph.recipient_hand {
            add_copies(&mut held, card.definition, 1)?;
        }
    }
    merge_max(&mut hard.hand_members, &held);
    let mut inspected = BTreeMap::new();
    for card in inspected_library_rows(graph).filter(|card| card.owner == owner) {
        inspected.insert(card.handle, card.definition);
        if let Some(depth) = card.depth
            && hard
                .library_positions
                .insert(depth, card.definition)
                .is_some_and(|known| known != card.definition)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let mut members = BTreeMap::new();
    for definition in inspected.values() {
        add_copies(&mut members, *definition, 1)?;
    }
    let mut positioned = BTreeMap::new();
    for definition in hard.library_positions.values() {
        add_copies(&mut positioned, *definition, 1)?;
    }
    for (definition, count) in members {
        let unpositioned = count.saturating_sub(positioned.get(&definition).copied().unwrap_or(0));
        if unpositioned == 0 {
            continue;
        }
        let minimum = hard.library_members.entry(definition).or_default();
        *minimum = (*minimum).max(unpositioned);
    }
    Ok(hard)
}

/// The inspected rows of the pending choice. An ordered look also discloses
/// each depth, so that a sampled library keeps the observed order.
fn inspected_library_rows(
    graph: &SemanticReferenceGraph,
) -> impl Iterator<Item = crate::SemanticInspectedCard> {
    graph
        .pending_object_choice
        .iter()
        .flat_map(|choice| {
            choice.inspected.iter().map(|card| {
                let mut card = card.clone();
                card.depth = card.depth.or_else(|| {
                    choice
                        .ordered_inspection
                        .iter()
                        .position(|handle| *handle == card.handle)
                        .and_then(|depth| u32::try_from(depth).ok())
                });
                card
            })
        })
        .chain(
            graph
                .pending_object_group
                .iter()
                .flat_map(|choice| choice.inspected.iter().cloned()),
        )
}

fn pin_revealed<'a>(
    graph: &SemanticReferenceGraph,
    owner: PlayerId,
    library: &'a ZoneKnowledge,
) -> Result<Cow<'a, ZoneKnowledge>, SimulationError> {
    let revealed = graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
        .chain(graph.visible_library.iter())
        .filter(|card| card.owner == owner)
        .collect::<Vec<_>>();
    let inspected = inspected_library_rows(graph)
        .filter(|card| card.owner == owner)
        .collect::<Vec<_>>();
    if revealed.is_empty() && inspected.is_empty() {
        return Ok(Cow::Borrowed(library));
    }
    let mut record = library.record().clone();
    let positions = revealed
        .into_iter()
        .map(|card| (card.depth, card.definition))
        .chain(
            inspected
                .iter()
                .filter_map(|card| card.depth.map(|depth| (depth, card.definition))),
        );
    for (depth, definition) in positions {
        if depth >= record.count
            || record
                .positions
                .insert(depth, definition)
                .is_some_and(|known| known != definition)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let mut positioned = BTreeMap::<CardDefId, u32>::new();
    for card in record.positions.values() {
        let count = positioned.entry(*card).or_default();
        *count = count.checked_add(1).ok_or(SimulationError::WorkBudget)?;
    }
    for (card, count) in positioned {
        let minimum = record.minimum.entry(card).or_default();
        *minimum = (*minimum).max(count);
    }
    let mut inspected_counts = BTreeMap::new();
    for card in inspected {
        add_copies(&mut inspected_counts, card.definition, 1)?;
    }
    merge_max(&mut record.minimum, &inspected_counts);
    ZoneKnowledge::restore(record)
        .map(Cow::Owned)
        .map_err(|_| SimulationError::InvalidObservation)
}

fn pin_visible_hand<'a>(
    graph: &SemanticReferenceGraph,
    owner: PlayerId,
    hand: &'a ZoneKnowledge,
) -> Result<Cow<'a, ZoneKnowledge>, SimulationError> {
    let mut visible = BTreeMap::<CardDefId, u32>::new();
    for card in graph
        .visible_other_hands
        .iter()
        .filter(|card| card.owner == owner)
    {
        let count = visible.entry(card.definition).or_default();
        *count = count.checked_add(1).ok_or(SimulationError::WorkBudget)?;
    }
    if visible.is_empty() {
        return Ok(Cow::Borrowed(hand));
    }
    let mut record = hand.record().clone();
    for (card, count) in visible {
        let minimum = record.minimum.entry(card).or_default();
        *minimum = (*minimum).max(count);
    }
    ZoneKnowledge::restore(record)
        .map(Cow::Owned)
        .map_err(|_| SimulationError::InvalidObservation)
}

/// Match public opaque occurrences to distinct decklist copies. Candidate
/// slot order is shuffled independently of the game's RNG; augmenting paths
/// avoid rejecting a legal assignment because an earlier row took its only
/// compatible card.
fn assign_opaque(
    pool: &BTreeMap<CardDefId, u32>,
    rows: &[&SemanticObjectState<AnalysisHandle>],
    eligible: &[BTreeSet<CardDefId>],
    rng: &mut DeterministicRng,
) -> Option<(
    BTreeMap<AnalysisHandle, CardDefId>,
    BTreeMap<CardDefId, u32>,
)> {
    if rows.len() != eligible.len() {
        return None;
    }
    if rows.is_empty() {
        return Some((BTreeMap::new(), pool.clone()));
    }
    let mut slots = pool
        .iter()
        .flat_map(|(card, count)| std::iter::repeat_n(*card, *count as usize))
        .collect::<Vec<_>>();
    if slots.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return None;
    }
    shuffle(&mut slots, rng)?;
    let candidates = eligible
        .iter()
        .map(|allowed| {
            let choices = slots
                .iter()
                .enumerate()
                .filter_map(|(index, card)| allowed.contains(card).then_some(index))
                .collect::<Vec<_>>();
            (!choices.is_empty()).then_some(choices)
        })
        .collect::<Option<Vec<_>>>()?;
    let mut order = (0..rows.len()).collect::<Vec<_>>();
    order.sort_by_key(|index| candidates[*index].len());
    let mut assigned_slot = vec![None; slots.len()];
    for row in order {
        let mut visited = vec![false; slots.len()];
        if !augment(row, &candidates, &mut assigned_slot, &mut visited) {
            return None;
        }
    }
    let mut assigned = BTreeMap::new();
    let mut remaining = pool.clone();
    for (slot, row) in assigned_slot.into_iter().enumerate() {
        if let Some(row) = row {
            let card = slots[slot];
            if assigned.insert(rows[row].handle, card).is_some() || !take(&mut remaining, card) {
                return None;
            }
        }
    }
    Some((assigned, remaining))
}

fn augment(
    row: usize,
    candidates: &[Vec<usize>],
    assigned_slot: &mut [Option<usize>],
    visited: &mut [bool],
) -> bool {
    for &slot in &candidates[row] {
        if visited[slot] {
            continue;
        }
        visited[slot] = true;
        if assigned_slot[slot]
            .is_none_or(|previous| augment(previous, candidates, assigned_slot, visited))
        {
            assigned_slot[slot] = Some(row);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod opaque_matching_tests {
    use super::augment;

    #[test]
    fn a_constrained_row_can_reassign_an_earlier_opaque_slot() {
        let candidates = [vec![0, 1], vec![0]];
        let mut assigned = [None, None];
        assert!(augment(0, &candidates, &mut assigned, &mut [false; 2]));
        assert!(augment(1, &candidates, &mut assigned, &mut [false; 2]));
        assert_eq!(assigned, [Some(1), Some(0)]);
    }
}

/// Whether a deal holds every card the recipient has a right to see.
fn grants_fit(rights: &SemanticHiddenRights, library: &[CardDefId], hand: &[CardDefId]) -> bool {
    let placed = rights
        .library_positions
        .iter()
        .all(|(position, card)| library.get(*position as usize) == Some(card));
    let unpositioned = |card: CardDefId| {
        (0..)
            .zip(library)
            .filter(|(index, value)| {
                **value == card && !rights.library_positions.contains_key(index)
            })
            .count()
    };
    let held = |card: CardDefId| hand.iter().filter(|value| **value == card).count();
    placed
        && rights
            .library_members
            .iter()
            .all(|(card, members)| unpositioned(*card) >= *members as usize)
        && rights
            .hand_members
            .iter()
            .all(|(card, members)| held(*card) >= *members as usize)
}

/// Whether this object is a physical card, whether it began in the main deck
/// or outside the game. This is not proof of starting-main provenance.
///
/// A token was already excluded here. A spell copy, a conjured card and any
/// other rules-created object are the same case and were not: each carries a
/// card definition, so reconciling it against the pool spent a copy the deck
/// never had. Fork copying a Fireball took the deck's only Fireball a second
/// time and the root refused to sample, which stopped the puzzle before any
/// search.
fn is_physical<H>(row: &SemanticObjectState<H>) -> bool {
    row.representation
        .known()
        .is_none_or(|representation| substrate_is_physical(&representation.substrate))
}

/// The predicate on its own, so the four substrate kinds can be stated.
const fn substrate_is_physical<O, C, E, T>(
    substrate: &crate::state::CardSubstrate<O, C, E, T>,
) -> bool {
    matches!(substrate, crate::state::CardSubstrate::Components { .. })
}

fn take(pool: &mut BTreeMap<CardDefId, u32>, card: CardDefId) -> bool {
    match pool.get_mut(&card) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        Some(_) | None => false,
    }
}

fn shuffle<T>(cards: &mut [T], rng: &mut DeterministicRng) -> Option<()> {
    for index in (1..cards.len()).rev() {
        let upper = u64::try_from(index + 1).ok()?;
        let other = usize::try_from(rng.uniform_index(upper).ok()?.result).ok()?;
        cards.swap(index, other);
    }
    Some(())
}

/// Opaque matching remains a bounded proposal. Given that assignment, hidden
/// zones use exact conditional uniform allocation rather than greedy anchors.
struct RootAllocation {
    opaque: BTreeMap<AnalysisHandle, CardDefId>,
    library: Vec<CardDefId>,
    hand: Vec<CardDefId>,
}

#[path = "semantic_hypothesis_library_top.rs"]
mod library_top;

#[derive(Clone, Copy)]
struct AllocationLibrary<'a> {
    knowledge: &'a ZoneKnowledge,
    top: Option<&'a BTreeSet<CardDefId>>,
}

fn draw_allocation(
    pool: &BTreeMap<CardDefId, u32>,
    opaque: &[&SemanticObjectState<AnalysisHandle>],
    eligible: &[BTreeSet<CardDefId>],
    library: AllocationLibrary<'_>,
    hand: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
    rng: &mut DeterministicRng,
) -> Result<RootAllocation, SimulationError> {
    let attempts = if opaque.is_empty() {
        1
    } else {
        MAX_SAMPLE_ATTEMPTS
    };
    for _ in 0..attempts {
        let Some((assigned, remaining)) = assign_opaque(pool, opaque, eligible, rng) else {
            continue;
        };
        match hidden_allocation::sample(&remaining, library.knowledge, hand, rights, rng) {
            Ok((mut cards, held)) => {
                match library_top::condition(
                    &mut cards,
                    library.knowledge,
                    rights,
                    library.top,
                    rng,
                ) {
                    Ok(()) => {}
                    Err(
                        SimulationError::InvalidObservation | SimulationError::IncompleteKnowledge,
                    ) => continue,
                    Err(error) => return Err(error),
                }
                if !library.knowledge.permits_order(&cards)
                    || !hand.permits_order(&held)
                    || !grants_fit(rights, &cards, &held)
                {
                    return Err(SimulationError::InvalidObservation);
                }
                return Ok(RootAllocation {
                    opaque: assigned,
                    library: cards,
                    hand: held,
                });
            }
            Err(SimulationError::InvalidObservation | SimulationError::IncompleteKnowledge) => {}
            Err(error) => return Err(error),
        }
    }
    Err(SimulationError::IncompleteKnowledge)
}

#[cfg(test)]
#[path = "semantic_hypothesis_tests.rs"]
mod semantic_hypothesis_tests;

impl crate::MagicEngine {
    /// The cards in `player`'s hidden zones -- its library from the top, then
    /// its hand -- for diagnostics that search a recipient root dealt this
    /// game's real hidden cards, so it can be compared with the live game's
    /// own search position by position. Never part of any recipient export.
    #[doc(hidden)]
    #[must_use]
    pub fn hidden_zone_cards(&self, player: PlayerId) -> (Vec<CardDefId>, Vec<CardDefId>) {
        let cards = |kind| {
            self.objects_in(self.location(kind, Some(player)))
                .iter()
                .filter(|object| {
                    kind != crate::state::ZoneKind::Hand
                        || self
                            .rules_query()
                            .object(**object)
                            .is_some_and(|state| !state.is_token())
                })
                .filter_map(|object| self.card_definition(*object))
                .collect::<Vec<_>>()
        };
        let mut library = cards(crate::state::ZoneKind::Library);
        library.reverse();
        (library, cards(crate::state::ZoneKind::Hand))
    }
}
