//! Shared V1/V2 fact decoding. Domain import owns semantic admission.

use vizier_content_magic::ManaColor;
use vizier_core::{DenseId, PlayerId};
use vizier_magic::{
    AnalysisCardSlot, AnalysisHandle, AnalysisIdentity, AnalysisKnownCard, AnalysisPermanent,
    AnalysisPermanentFacts, AnalysisZone,
};
use vizier_protocol::vizier::analysis::v1 as wire;

use super::{WireError, WireErrorKind, required};

pub(super) fn decode_permanent(value: wire::Permanent) -> Result<AnalysisPermanent, WireError> {
    use wire::permanent::Identity;
    let identity = match required(value.identity, "analysis.identity")? {
        Identity::CardDefinition(id) => AnalysisIdentity::Card(DenseId::from_index(id)),
        Identity::TokenDefinition(id) => AnalysisIdentity::Token(DenseId::from_index(id)),
        Identity::Unknown(_) => AnalysisIdentity::Unknown,
    };
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ];
    let valid = colors
        .iter()
        .fold(0, |mask, color| mask | u32::from(color.runtime_bit()));
    if value.color_mask & !valid != 0 {
        return Err(WireError::new(
            WireErrorKind::InvalidBits,
            "analysis.colors",
        ));
    }
    Ok(AnalysisPermanent {
        handle: AnalysisHandle(value.handle),
        facts: AnalysisPermanentFacts {
            identity,
            owner: PlayerId(value.owner),
            controller: PlayerId(value.controller),
            tapped: value.tapped,
            phased_out: value.phased_out,
            face_down: value.face_down,
            damage: value.damage,
            power: value.power,
            toughness: value.toughness,
            counters: value
                .counters
                .into_iter()
                .map(|counter| {
                    (
                        vizier_magic::state::CounterKindId(counter.kind),
                        counter.amount,
                    )
                })
                .collect(),
            colors: colors
                .into_iter()
                .filter(|color| value.color_mask & u32::from(color.runtime_bit()) != 0)
                .collect(),
        },
    })
}

pub(super) fn decode_zone(value: wire::Zone) -> Result<AnalysisZone, WireError> {
    Ok(AnalysisZone {
        kind: super::decode_zone(value.kind)?,
        owner: value.owner.map(PlayerId),
        cards: value
            .cards
            .into_iter()
            .map(|card| {
                Ok(match required(card.kind, "analysis.card_slot")? {
                    wire::card_slot::Kind::Known(card) => {
                        AnalysisCardSlot::Known(AnalysisKnownCard {
                            handle: AnalysisHandle(card.handle),
                            definition: DenseId::from_index(card.definition),
                            owner: PlayerId(card.owner),
                        })
                    }
                    wire::card_slot::Kind::Unknown(_) => AnalysisCardSlot::Unknown,
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}
