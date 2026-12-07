//! Explicit completion assumptions. This is not a trusted restore format.

use prost::Message;
use vizier_core::{DenseId, PlayerId};
use vizier_magic::{
    AnalysisHandle, HypothesisCard, HypothesisZone, MAX_COMBAT_ANALYSIS_CARDS,
    MAX_COMBAT_ANALYSIS_ZONES, MAX_SIMULATION_MANA_UNITS, MAX_SIMULATION_PAST_OBJECTS,
    SimulationHypothesis, SimulationManaPool, SimulationObservation, SimulationPastCard,
    SimulationPastHandle,
};
use vizier_protocol::vizier::analysis::v8 as wire;

use super::{WireError, WireErrorKind, analysis_simulation};

/// Encodes explicit assumed cards/order against one independent root epoch.
#[must_use]
pub fn encode_simulation_hypothesis(epoch: u64, value: &SimulationHypothesis) -> Vec<u8> {
    wire::SimulationHypothesis {
        schema_version: SimulationObservation::SCHEMA_VERSION,
        root_epoch: epoch,
        id: value.id,
        past_cards: value
            .past_cards
            .iter()
            .map(|card| wire::SimulationPastCard {
                past: card.past.0,
                current_card: card.current_card.0,
            })
            .collect(),
        independent_seed: value.independent_seed.to_vec(),
        mana_pools: value
            .mana_pools
            .iter()
            .map(|pool| wire::SimulationManaPool {
                player: pool.player.0,
                order: Some(analysis_simulation::encode_mana_order(&pool.order)),
            })
            .collect(),
        declared_decks: value
            .declared_decks
            .iter()
            .map(super::analysis_decks::encode)
            .collect(),
        zones: value
            .zones
            .iter()
            .map(|zone| wire::HypothesisZone {
                kind: super::encode_zone(zone.kind),
                owner: zone.owner.map(|player| player.0),
                cards: zone
                    .cards
                    .iter()
                    .map(|card| wire::HypothesisCard {
                        definition: card.definition.index(),
                        owner: card.owner.0,
                        known_handle: card.known_handle.map(|handle| handle.0),
                    })
                    .collect(),
            })
            .collect(),
    }
    .encode_to_vec()
}

/// Decodes a bounded hypothesis; the engine validates its contents against the
/// admitted observation and declared inventory before allocating a branch.
///
/// # Errors
/// Rejects malformed or oversized input, invalid epochs/seeds and versions.
pub fn decode_simulation_hypothesis(
    bytes: &[u8],
) -> Result<(u64, SimulationHypothesis), WireError> {
    analysis_simulation::check_size(bytes)?;
    let value = wire::SimulationHypothesis::decode(bytes)
        .map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    analysis_simulation::check_version(value.schema_version)?;
    if value.root_epoch == 0 || value.id == 0 {
        return Err(error(WireErrorKind::InvalidId));
    }
    if value.past_cards.len() > MAX_SIMULATION_PAST_OBJECTS
        || value.declared_decks.len() != 2
        || value.mana_pools.len() != 2
        || value
            .mana_pools
            .iter()
            .filter_map(|pool| pool.order.as_ref())
            .map(|order| order.kinds.len())
            .sum::<usize>()
            > MAX_SIMULATION_MANA_UNITS
        || value.zones.len() > MAX_COMBAT_ANALYSIS_ZONES
        || value
            .declared_decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
        || value
            .zones
            .iter()
            .map(|zone| zone.cards.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    let hypothesis = SimulationHypothesis {
        id: value.id,
        past_cards: value
            .past_cards
            .into_iter()
            .map(|card| {
                if card.past == 0 || card.current_card == 0 {
                    return Err(error(WireErrorKind::InvalidId));
                }
                Ok(SimulationPastCard {
                    past: SimulationPastHandle(card.past),
                    current_card: AnalysisHandle(card.current_card),
                })
            })
            .collect::<Result<_, WireError>>()?,
        mana_pools: value
            .mana_pools
            .into_iter()
            .map(|pool| {
                if pool.player == 0 {
                    return Err(error(WireErrorKind::InvalidId));
                }
                Ok(SimulationManaPool {
                    player: PlayerId(pool.player),
                    order: analysis_simulation::decode_mana_order(super::required(
                        pool.order,
                        "simulation.hypothesis.mana_order",
                    )?)?,
                })
            })
            .collect::<Result<_, WireError>>()?,
        independent_seed: value
            .independent_seed
            .try_into()
            .map_err(|_| error(WireErrorKind::InvalidHash))?,
        declared_decks: value
            .declared_decks
            .into_iter()
            .map(super::analysis_decks::decode)
            .collect(),
        zones: value
            .zones
            .into_iter()
            .map(|zone| {
                Ok(HypothesisZone {
                    kind: super::decode_zone(zone.kind)?,
                    owner: zone.owner.map(PlayerId),
                    cards: zone
                        .cards
                        .into_iter()
                        .map(|card| HypothesisCard {
                            definition: DenseId::from_index(card.definition),
                            owner: PlayerId(card.owner),
                            known_handle: card.known_handle.map(AnalysisHandle),
                        })
                        .collect(),
                })
            })
            .collect::<Result<_, WireError>>()?,
    };
    Ok((value.root_epoch, hypothesis))
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.hypothesis")
}
