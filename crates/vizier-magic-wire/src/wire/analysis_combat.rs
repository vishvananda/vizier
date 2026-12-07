//! Bounded, versioned input for an independently owned combat query context.

use prost::Message;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::{
    AnalysisHandle, AnalysisPlayer, CombatAnalysisObservation, CombatAnalysisProfileId,
    CombatAnalysisReason, CombatBlockQuery, CombatQueryResult, MAX_COMBAT_ANALYSIS_CARDS,
    MAX_COMBAT_ANALYSIS_PERMANENTS, MAX_COMBAT_ANALYSIS_ZONES,
};
use vizier_protocol::vizier::analysis::{v1 as facts, v2 as wire};

use super::{WireError, WireErrorKind, analysis_facts, analysis_observation};

pub const MAXIMUM_ANALYSIS_OBSERVATION_BYTES: usize = 1024 * 1024;
pub const MAXIMUM_ANALYSIS_QUERY_BYTES: usize = 128;

/// Encodes snapshot-local facts. Semantic profile admission occurs on import.
#[must_use]
pub fn encode_combat_observation(value: &CombatAnalysisObservation) -> Vec<u8> {
    wire::CombatObservation {
        schema_version: CombatAnalysisObservation::SCHEMA_VERSION,
        cardpack_hash: value.cardpack_hash.0.to_vec(),
        viewer: value.viewer.0,
        profile: match value.profile {
            CombatAnalysisProfileId::PrintedCombatV1 => wire::CombatProfile::PrintedCombatV1 as i32,
            CombatAnalysisProfileId::Unsupported => wire::CombatProfile::Unsupported as i32,
        },
        players: value
            .players
            .iter()
            .map(|player| facts::Player {
                id: player.id.0,
                life: player.life,
            })
            .collect(),
        battlefield: value
            .battlefield
            .iter()
            .map(analysis_observation::encode_permanent)
            .collect(),
        zones: value
            .zones
            .iter()
            .map(analysis_observation::encode_zone)
            .collect(),
    }
    .encode_to_vec()
}

/// Decodes a bounded V2 message; the independent importer validates its facts.
///
/// # Errors
/// Returns a stable wire error for malformed, oversized or unsupported input.
pub fn decode_combat_observation(bytes: &[u8]) -> Result<CombatAnalysisObservation, WireError> {
    check_size(bytes, MAXIMUM_ANALYSIS_OBSERVATION_BYTES)?;
    let value = wire::CombatObservation::decode(bytes)
        .map_err(|_| WireError::new(WireErrorKind::MalformedProtobuf, "analysis.observation"))?;
    check_version(value.schema_version)?;
    let profile = match wire::CombatProfile::try_from(value.profile) {
        Ok(wire::CombatProfile::PrintedCombatV1) => CombatAnalysisProfileId::PrintedCombatV1,
        Ok(wire::CombatProfile::Unsupported) => CombatAnalysisProfileId::Unsupported,
        _ => {
            return Err(WireError::new(
                WireErrorKind::UnsupportedVersion,
                "analysis.profile",
            ));
        }
    };
    check_collections(&value)?;
    let hash = value
        .cardpack_hash
        .try_into()
        .map_err(|_| WireError::new(WireErrorKind::InvalidHash, "analysis.cardpack_hash"))?;
    Ok(CombatAnalysisObservation {
        profile,
        cardpack_hash: Hash256(hash),
        viewer: PlayerId(value.viewer),
        players: value
            .players
            .into_iter()
            .map(|player| AnalysisPlayer {
                id: PlayerId(player.id),
                life: player.life,
            })
            .collect(),
        battlefield: value
            .battlefield
            .into_iter()
            .map(analysis_facts::decode_permanent)
            .collect::<Result<_, _>>()?,
        zones: value
            .zones
            .into_iter()
            .map(analysis_facts::decode_zone)
            .collect::<Result<_, _>>()?,
    })
}

/// Encodes a pair query against an epoch returned by the analysis importer.
#[must_use]
pub fn encode_combat_query(epoch: u64, query: CombatBlockQuery) -> Vec<u8> {
    wire::CombatQueryRequest {
        schema_version: CombatAnalysisObservation::SCHEMA_VERSION,
        epoch,
        blocker: query.blocker.0,
        attacker: query.attacker.0,
    }
    .encode_to_vec()
}

/// Decodes a pair query without treating its handles as live engine IDs.
///
/// # Errors
/// Returns a stable wire error for malformed, oversized or unsupported input.
pub fn decode_combat_query(bytes: &[u8]) -> Result<(u64, CombatBlockQuery), WireError> {
    check_size(bytes, MAXIMUM_ANALYSIS_QUERY_BYTES)?;
    let value = wire::CombatQueryRequest::decode(bytes)
        .map_err(|_| WireError::new(WireErrorKind::MalformedProtobuf, "analysis.query"))?;
    check_version(value.schema_version)?;
    if value.epoch == 0 {
        return Err(WireError::new(WireErrorKind::InvalidId, "analysis.epoch"));
    }
    Ok((
        value.epoch,
        CombatBlockQuery {
            blocker: AnalysisHandle(value.blocker),
            attacker: AnalysisHandle(value.attacker),
        },
    ))
}

/// Encodes exact pair eligibility or a typed reason why it cannot be decided.
#[must_use]
pub fn encode_combat_query_result(epoch: u64, result: CombatQueryResult) -> Vec<u8> {
    use wire::combat_query_response::Result;
    let result = match result {
        CombatQueryResult::Exact(value) => Result::Exact(value),
        CombatQueryResult::Indeterminate(reason) => Result::Indeterminate(match reason {
            CombatAnalysisReason::UnsupportedProfile => {
                wire::CombatIndeterminate::UnsupportedProfile
            }
            CombatAnalysisReason::UnknownIdentity => wire::CombatIndeterminate::UnknownIdentity,
            CombatAnalysisReason::IncompletePublicFacts => {
                wire::CombatIndeterminate::IncompletePublicFacts
            }
            CombatAnalysisReason::InvalidHandle => wire::CombatIndeterminate::InvalidHandle,
        } as i32),
    };
    wire::CombatQueryResponse {
        schema_version: CombatAnalysisObservation::SCHEMA_VERSION,
        epoch,
        result: Some(result),
    }
    .encode_to_vec()
}

fn check_collections(value: &wire::CombatObservation) -> Result<(), WireError> {
    // Bound decoded collections before allocating another domain representation.
    let cards: usize = value.zones.iter().map(|zone| zone.cards.len()).sum();
    let counters: usize = value
        .battlefield
        .iter()
        .map(|card| card.counters.len())
        .sum();
    if value.players.len() > 2
        || value.battlefield.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
        || value.zones.len() > MAX_COMBAT_ANALYSIS_ZONES
        || cards > MAX_COMBAT_ANALYSIS_CARDS
        || counters > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "analysis.collections",
        ));
    }
    Ok(())
}

fn check_version(version: u32) -> Result<(), WireError> {
    if version != CombatAnalysisObservation::SCHEMA_VERSION {
        return Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "analysis.version",
        ));
    }
    Ok(())
}

fn check_size(bytes: &[u8], maximum: usize) -> Result<(), WireError> {
    if bytes.len() > maximum {
        return Err(WireError::new(
            WireErrorKind::MessageTooLarge,
            "analysis.bytes",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "analysis_combat_tests.rs"]
mod tests;
