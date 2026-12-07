//! Sampling without replacement from declared decklists and permitted facts.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;
use vizier_core::{CanonicalHasher, DeterministicRng, PlayerId};

use crate::{
    AnalysisHandle, AnalysisIdentity, CardPack, HypothesisCard, HypothesisZone,
    MAX_COMBAT_ANALYSIS_CARDS, MAX_COMBAT_ANALYSIS_PERMANENTS, MAX_COMBAT_ANALYSIS_ZONES,
    SimulationDecklist, SimulationHypothesis, SimulationKnowledgeAdmission, SimulationManaPool,
    SimulationObservation, SimulationZoneKnowledge,
};

#[path = "belief_past.rs"]
mod past;

type Stock = BTreeMap<PlayerId, Vec<CardDefId>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplingError {
    InvalidIdentity,
    ContentMismatch,
    InvalidDecklist,
    InvalidObservation,
    IncompleteKnowledge,
    UnknownBattlefield,
    InconsistentCounts,
    InconsistentPositions,
    OwnershipConstraints,
    LimitExceeded,
}

impl std::fmt::Display for SamplingError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "hypothesis sampling: {self:?}")
    }
}

impl std::error::Error for SamplingError {}

struct PreparedZone {
    kind: crate::state::ZoneKind,
    owner: Option<PlayerId>,
    owners: Vec<PlayerId>,
    cards: Vec<Option<HypothesisCard>>,
}

/// Samples one explicit hypothesis. Decklist order is ignored; known cards are
/// removed from the declared inventory before any unknown slots are filled.
/// The seed is caller-owned bot randomness, never a live match RNG seed.
///
/// # Errors
/// Rejects inconsistent counts, positions, identities, ownership constraints or
/// bounds. It never pads a missing deck with invented cards.
pub fn sample_hypothesis(
    pack: &CardPack,
    observation: &SimulationObservation,
    decks: &[SimulationDecklist],
    seed: [u8; 32],
    id: u64,
) -> Result<SimulationHypothesis, SamplingError> {
    validate_input(pack, observation, id)?;
    let (mut stock, declared_decks) = deck_stock(pack, observation, decks)?;
    let mut handles = BTreeSet::new();
    for permanent in &observation.battlefield {
        unique_handle(&mut handles, permanent.handle)?;
        let AnalysisIdentity::Card(definition) = permanent.facts.identity else {
            return Err(SamplingError::UnknownBattlefield);
        };
        withdraw(&mut stock, permanent.facts.owner, definition)?;
    }
    let mut identity = CanonicalHasher::new(b"vizier-belief-context-v1");
    identity.bytes(&observation.cardpack_hash.0);
    identity.u32(observation.viewer.0);
    let mut rng = DeterministicRng::new_domain(b"vizier-belief-v1", &identity.finish().0, seed, id);
    let mut zones: Vec<_> = observation.zones.iter().collect();
    zones.sort_by_key(|zone| (zone.kind, zone.owner));
    if zones
        .windows(2)
        .any(|pair| (pair[0].kind, pair[0].owner) == (pair[1].kind, pair[1].owner))
    {
        return Err(SamplingError::InvalidObservation);
    }
    let mut prepared = zones
        .into_iter()
        .map(|zone| prepare(zone, &mut stock, &mut handles, &mut rng))
        .collect::<Result<Vec<_>, _>>()?;
    fill_unknowns(&mut prepared, &mut stock, &mut rng)?;
    if stock.values().any(|cards| !cards.is_empty()) {
        return Err(SamplingError::InconsistentCounts);
    }
    let zones = prepared
        .into_iter()
        .map(|zone| {
            Ok(HypothesisZone {
                kind: zone.kind,
                owner: zone.owner,
                cards: zone
                    .cards
                    .into_iter()
                    .map(|card| card.ok_or(SamplingError::InconsistentCounts))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect::<Result<_, SamplingError>>()?;
    let mut engine_seed = CanonicalHasher::new(b"vizier-hypothesis-engine-rng-v1");
    engine_seed.bytes(&seed);
    engine_seed.u64(id);
    Ok(SimulationHypothesis {
        id,
        independent_seed: engine_seed.finish().0,
        declared_decks,
        zones,
        mana_pools: sample_mana(observation, &mut rng)?,
        past_cards: past::sample(observation, &mut rng)?,
    })
}

fn sample_mana(
    observation: &SimulationObservation,
    rng: &mut DeterministicRng,
) -> Result<Vec<SimulationManaPool>, SamplingError> {
    let mut players = observation.players.iter().collect::<Vec<_>>();
    players.sort_by_key(|player| player.id);
    players
        .into_iter()
        .map(|player| {
            let order = if let Some(known) = &player.known_mana_order {
                known.clone()
            } else {
                let mut order = player
                    .mana_multiset()
                    .map_err(|_| SamplingError::InvalidObservation)?;
                for remaining in (2..=order.len()).rev() {
                    let selected = random_index(rng, remaining)?;
                    order.swap(remaining - 1, selected);
                }
                order
            };
            Ok(SimulationManaPool {
                player: player.id,
                order,
            })
        })
        .collect()
}

fn validate_input(
    pack: &CardPack,
    observation: &SimulationObservation,
    id: u64,
) -> Result<(), SamplingError> {
    observation
        .validate_mana_knowledge()
        .map_err(|_| SamplingError::InvalidObservation)?;
    if id == 0 {
        return Err(SamplingError::InvalidIdentity);
    }
    if pack.canonical_hash() != observation.cardpack_hash {
        return Err(SamplingError::ContentMismatch);
    }
    if observation.knowledge != SimulationKnowledgeAdmission::Complete {
        return Err(SamplingError::IncompleteKnowledge);
    }
    if observation.battlefield.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
        || observation.zones.len() > MAX_COMBAT_ANALYSIS_ZONES
        || observation
            .zones
            .iter()
            .map(|zone| u64::from(zone.count))
            .sum::<u64>()
            > MAX_COMBAT_ANALYSIS_CARDS as u64
    {
        return Err(SamplingError::LimitExceeded);
    }
    let players: BTreeSet<_> = observation.players.iter().map(|player| player.id).collect();
    if observation.players.len() != 2
        || players.len() != 2
        || players.contains(&PlayerId(0))
        || !players.contains(&observation.viewer)
    {
        return Err(SamplingError::InvalidObservation);
    }
    Ok(())
}

fn deck_stock(
    pack: &CardPack,
    observation: &SimulationObservation,
    decks: &[SimulationDecklist],
) -> Result<(Stock, Vec<SimulationDecklist>), SamplingError> {
    if decks.len() != 2
        || decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(SamplingError::InvalidDecklist);
    }
    let mut stock = Stock::new();
    for deck in decks {
        if !observation
            .players
            .iter()
            .any(|player| player.id == deck.player)
            || deck
                .definitions
                .iter()
                .any(|definition| pack.get(*definition).is_none())
        {
            return Err(SamplingError::InvalidDecklist);
        }
        let mut definitions = deck.definitions.clone();
        definitions.sort_unstable();
        if stock.insert(deck.player, definitions).is_some() {
            return Err(SamplingError::InvalidDecklist);
        }
    }
    let canonical = stock
        .iter()
        .map(|(&player, definitions)| SimulationDecklist {
            player,
            definitions: definitions.clone(),
        })
        .collect();
    Ok((stock, canonical))
}

fn prepare(
    zone: &SimulationZoneKnowledge,
    stock: &mut Stock,
    handles: &mut BTreeSet<AnalysisHandle>,
    rng: &mut DeterministicRng,
) -> Result<PreparedZone, SamplingError> {
    let count = usize::try_from(zone.count).map_err(|_| SamplingError::LimitExceeded)?;
    if zone.known.len() > count || zone.positions.len() > zone.known.len() {
        return Err(SamplingError::InconsistentCounts);
    }
    let owners: BTreeSet<_> = zone.allowed_unknown_owners.iter().copied().collect();
    if owners.len() != zone.allowed_unknown_owners.len()
        || owners.iter().any(|owner| !stock.contains_key(owner))
    {
        return Err(SamplingError::OwnershipConstraints);
    }
    let mut known = BTreeMap::new();
    for card in &zone.known {
        unique_handle(handles, card.handle)?;
        withdraw(stock, card.owner, card.definition)?;
        known.insert(card.handle, card);
    }
    let mut cards = vec![None; count];
    for position in &zone.positions {
        let card = known
            .remove(&position.card)
            .ok_or(SamplingError::InconsistentPositions)?;
        let index =
            usize::try_from(position.index).map_err(|_| SamplingError::InconsistentPositions)?;
        let slot = cards
            .get_mut(index)
            .ok_or(SamplingError::InconsistentPositions)?;
        if slot.is_some() {
            return Err(SamplingError::InconsistentPositions);
        }
        *slot = Some(HypothesisCard {
            definition: card.definition,
            owner: card.owner,
            known_handle: Some(card.handle),
        });
    }
    let mut free: Vec<_> = cards
        .iter()
        .enumerate()
        .filter_map(|(index, card)| card.is_none().then_some(index))
        .collect();
    for card in known.into_values() {
        let choice = random_index(rng, free.len())?;
        let index = free.swap_remove(choice);
        cards[index] = Some(HypothesisCard {
            definition: card.definition,
            owner: card.owner,
            known_handle: Some(card.handle),
        });
    }
    Ok(PreparedZone {
        kind: zone.kind,
        owner: zone.owner,
        owners: owners.into_iter().collect(),
        cards,
    })
}

fn fill_unknowns(
    zones: &mut [PreparedZone],
    stock: &mut Stock,
    rng: &mut DeterministicRng,
) -> Result<(), SamplingError> {
    // There are two players. Fulfill singleton owner constraints first; the
    // remaining slots can accept either player and cannot starve a constraint.
    let mut slots = Vec::new();
    for (zone, prepared) in zones.iter().enumerate() {
        for (index, card) in prepared.cards.iter().enumerate() {
            if card.is_none() {
                slots.push((prepared.owners.len(), zone, index));
            }
        }
    }
    slots.sort_unstable();
    for (_, zone, index) in slots {
        let total = zones[zone]
            .owners
            .iter()
            .map(|owner| stock[owner].len())
            .sum();
        let mut choice = random_index(rng, total)?;
        let mut selected = None;
        for &owner in &zones[zone].owners {
            let cards = stock
                .get_mut(&owner)
                .ok_or(SamplingError::OwnershipConstraints)?;
            if choice < cards.len() {
                selected = Some(HypothesisCard {
                    definition: cards.swap_remove(choice),
                    owner,
                    known_handle: None,
                });
                break;
            }
            choice -= cards.len();
        }
        zones[zone].cards[index] = Some(selected.ok_or(SamplingError::OwnershipConstraints)?);
    }
    Ok(())
}

fn withdraw(
    stock: &mut Stock,
    owner: PlayerId,
    definition: CardDefId,
) -> Result<(), SamplingError> {
    let cards = stock
        .get_mut(&owner)
        .ok_or(SamplingError::InvalidObservation)?;
    let index = cards
        .binary_search(&definition)
        .map_err(|_| SamplingError::InconsistentCounts)?;
    cards.remove(index);
    Ok(())
}

fn unique_handle(
    handles: &mut BTreeSet<AnalysisHandle>,
    handle: AnalysisHandle,
) -> Result<(), SamplingError> {
    if handle.0 == 0 || !handles.insert(handle) {
        return Err(SamplingError::InvalidObservation);
    }
    Ok(())
}

fn random_index(rng: &mut DeterministicRng, count: usize) -> Result<usize, SamplingError> {
    let draw = rng
        .uniform_index(u64::try_from(count).map_err(|_| SamplingError::LimitExceeded)?)
        .map_err(|_| SamplingError::InconsistentCounts)?;
    usize::try_from(draw.result).map_err(|_| SamplingError::LimitExceeded)
}

#[cfg(test)]
#[path = "belief_tests.rs"]
mod tests;
