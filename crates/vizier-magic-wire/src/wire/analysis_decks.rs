//! Shared typed unordered inventories and the trusted export request envelope.

use prost::Message;
use vizier_core::{DenseId, PlayerId};
use vizier_magic::{
    MAX_COMBAT_ANALYSIS_CARDS, SimulationDecklist, SimulationObservation, SimulationProfileId,
};
use vizier_protocol::vizier::analysis::v8 as wire;

use super::{WireError, WireErrorKind, analysis_simulation};

pub struct SimulationDeclaredPrior {
    pub profile: SimulationProfileId,
    pub decks: Vec<SimulationDecklist>,
}

#[must_use]
pub fn encode_simulation_decklists(decks: &[SimulationDecklist]) -> Vec<u8> {
    encode_simulation_prior(SimulationProfileId::DeclaredPrintedCombatV1, decks)
}

#[must_use]
pub fn encode_simulation_prior(
    profile: SimulationProfileId,
    decks: &[SimulationDecklist],
) -> Vec<u8> {
    wire::DeclaredDecks {
        profile: encode_profile(profile),
        schema_version: SimulationObservation::SCHEMA_VERSION,
        decks: decks.iter().map(encode).collect(),
    }
    .encode_to_vec()
}

/// # Errors
/// Rejects malformed versions, missing/duplicate owners and oversized priors.
pub fn decode_simulation_decklists(bytes: &[u8]) -> Result<Vec<SimulationDecklist>, WireError> {
    let prior = decode_simulation_prior(bytes)?;
    if prior.profile != SimulationProfileId::DeclaredPrintedCombatV1 {
        return Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "simulation.decks.profile",
        ));
    }
    Ok(prior.decks)
}

/// # Errors
/// Rejects missing/unknown profiles, malformed inventories and oversized priors.
pub fn decode_simulation_prior(bytes: &[u8]) -> Result<SimulationDeclaredPrior, WireError> {
    analysis_simulation::check_size(bytes)?;
    let value = wire::DeclaredDecks::decode(bytes)
        .map_err(|_| WireError::new(WireErrorKind::MalformedProtobuf, "simulation.decks"))?;
    analysis_simulation::check_version(value.schema_version)?;
    if value.decks.len() != 2
        || value
            .decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "simulation.decks",
        ));
    }
    if value.decks[0].player == value.decks[1].player
        || value.decks.iter().any(|deck| deck.player == 0)
    {
        return Err(WireError::new(WireErrorKind::InvalidId, "simulation.decks"));
    }
    let profile = decode_profile(value.profile)?;
    if !profile.is_declared() {
        return Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "simulation.decks.profile",
        ));
    }
    Ok(SimulationDeclaredPrior {
        profile,
        decks: value.decks.into_iter().map(decode).collect(),
    })
}

pub(super) fn encode(deck: &SimulationDecklist) -> wire::Decklist {
    wire::Decklist {
        player: deck.player.0,
        definitions: deck.definitions.iter().map(|card| card.index()).collect(),
    }
}

pub(super) fn decode(deck: wire::Decklist) -> SimulationDecklist {
    SimulationDecklist {
        player: PlayerId(deck.player),
        definitions: deck
            .definitions
            .into_iter()
            .map(DenseId::from_index)
            .collect(),
    }
}

pub(super) fn encode_profile(profile: SimulationProfileId) -> i32 {
    (match profile {
        SimulationProfileId::PrintedCombatV1 => wire::SimulationProfile::PrintedCombatV1,
        SimulationProfileId::DeclaredPrintedCombatV1 => {
            wire::SimulationProfile::DeclaredPrintedCombatV1
        }
        SimulationProfileId::DeclaredTapDamageV1 => wire::SimulationProfile::DeclaredTapDamageV1,
        SimulationProfileId::DeclaredTargetedSpellsV1 => {
            wire::SimulationProfile::DeclaredTargetedSpellsV1
        }
        SimulationProfileId::Unsupported => wire::SimulationProfile::Unsupported,
    }) as i32
}

pub(super) fn decode_profile(profile: i32) -> Result<SimulationProfileId, WireError> {
    match wire::SimulationProfile::try_from(profile) {
        Ok(wire::SimulationProfile::PrintedCombatV1) => Ok(SimulationProfileId::PrintedCombatV1),
        Ok(wire::SimulationProfile::DeclaredPrintedCombatV1) => {
            Ok(SimulationProfileId::DeclaredPrintedCombatV1)
        }
        Ok(wire::SimulationProfile::DeclaredTapDamageV1) => {
            Ok(SimulationProfileId::DeclaredTapDamageV1)
        }
        Ok(wire::SimulationProfile::DeclaredTargetedSpellsV1) => {
            Ok(SimulationProfileId::DeclaredTargetedSpellsV1)
        }
        Ok(wire::SimulationProfile::Unsupported) => Ok(SimulationProfileId::Unsupported),
        _ => Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "simulation.profile",
        )),
    }
}
