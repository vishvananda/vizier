//! Serialization of the independent, explicitly incomplete analysis boundary.

use prost::Message;
use vizier_magic::{
    AnalysisCardSlot, AnalysisIdentity, AnalysisObservation, AnalysisPermanent,
    AnalysisUnavailable, AnalysisZone,
};
use vizier_protocol::vizier::analysis::v1 as wire;

/// Encodes all V1 observation fields, including the uniform unavailable reason.
/// This message is not accepted by checkpoint restore or any browser command.
#[must_use]
pub fn encode_analysis_observation(value: &AnalysisObservation) -> Vec<u8> {
    wire::Observation {
        schema_version: AnalysisObservation::SCHEMA_VERSION,
        cardpack_hash: value.cardpack_hash.0.to_vec(),
        viewer: value.viewer.0,
        turn: Some(wire::Turn {
            ordinal: value.turn.ordinal,
            active_player: value.turn.active_player.map(|player| player.0),
            phase: super::encode_phase(value.turn.phase),
            step: value.turn.step.map(super::encode_step),
        }),
        players: value
            .players
            .iter()
            .map(|player| wire::Player {
                id: player.id.0,
                life: player.life,
            })
            .collect(),
        battlefield: value.battlefield.iter().map(encode_permanent).collect(),
        zones: value.zones.iter().map(encode_zone).collect(),
        simulation_admission: match value.simulation_admission() {
            AnalysisUnavailable::PublicSemanticsIncomplete => {
                wire::SimulationAdmission::PublicSemanticsIncomplete as i32
            }
        },
    }
    .encode_to_vec()
}

pub(super) fn encode_permanent(card: &AnalysisPermanent) -> wire::Permanent {
    let facts = &card.facts;
    wire::Permanent {
        handle: card.handle.0,
        identity: Some(match facts.identity {
            AnalysisIdentity::Card(id) => wire::permanent::Identity::CardDefinition(id.index()),
            AnalysisIdentity::Token(id) => wire::permanent::Identity::TokenDefinition(id.index()),
            AnalysisIdentity::Unknown => wire::permanent::Identity::Unknown(wire::UnknownCard {}),
        }),
        owner: facts.owner.0,
        controller: facts.controller.0,
        tapped: facts.tapped,
        phased_out: facts.phased_out,
        face_down: facts.face_down,
        damage: facts.damage,
        power: facts.power,
        toughness: facts.toughness,
        counters: facts
            .counters
            .iter()
            .map(|(kind, amount)| wire::Counter {
                kind: kind.0,
                amount: *amount,
            })
            .collect(),
        color_mask: facts
            .colors
            .iter()
            .fold(0, |mask, color| mask | u32::from(color.runtime_bit())),
    }
}

pub(super) fn encode_zone(zone: &AnalysisZone) -> wire::Zone {
    wire::Zone {
        kind: super::encode_zone(zone.kind),
        owner: zone.owner.map(|player| player.0),
        cards: zone
            .cards
            .iter()
            .map(|card| wire::CardSlot {
                kind: Some(match card {
                    AnalysisCardSlot::Known(card) => {
                        wire::card_slot::Kind::Known(wire::KnownCard {
                            handle: card.handle.0,
                            definition: card.definition.index(),
                            owner: card.owner.0,
                        })
                    }
                    AnalysisCardSlot::Unknown => {
                        wire::card_slot::Kind::Unknown(wire::UnknownCard {})
                    }
                }),
            })
            .collect(),
    }
}

#[cfg(test)]
#[path = "analysis_observation_tests.rs"]
mod tests;
