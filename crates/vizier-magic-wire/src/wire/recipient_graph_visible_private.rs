//! Recipient-visible identities in otherwise private zones.

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, CardPack, SemanticHandCard, SemanticRevealedDrawCard, SemanticVisibleHandCard,
};

use super::{WireError, WireErrorKind, Wired, nonzero, proto};

pub(super) fn validate_order(
    recipient: &[SemanticHandCard],
    other: &[SemanticVisibleHandCard],
) -> Wired<()> {
    if recipient
        .windows(2)
        .any(|pair| pair[0].handle >= pair[1].handle)
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.recipient_hand",
        ));
    }
    if other
        .windows(2)
        .any(|pair| (pair[0].owner, pair[0].handle) >= (pair[1].owner, pair[1].handle))
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.visible_other_hands",
        ));
    }
    Ok(())
}

pub(super) fn encode_revealed(
    card: Option<&SemanticRevealedDrawCard>,
) -> Wired<Option<proto::RevealedDrawCard>> {
    card.map(encode_revealed_card).transpose()
}

pub(super) fn encode_library_cards(
    cards: &[SemanticRevealedDrawCard],
) -> Wired<Vec<proto::RevealedDrawCard>> {
    cards.iter().map(encode_revealed_card).collect()
}

fn encode_revealed_card(card: &SemanticRevealedDrawCard) -> Wired<proto::RevealedDrawCard> {
    Ok(proto::RevealedDrawCard {
        handle: card.handle.0,
        definition: card.definition.index(),
        owner: card.owner.0,
        depth: card.depth,
        perpetual: super::encode_record(&card.perpetual)?,
    })
}

pub(super) fn encode_recipient_hand(
    cards: &[SemanticHandCard],
) -> Wired<Vec<proto::VisibleHandCard>> {
    cards
        .iter()
        .map(|card| {
            Ok(proto::VisibleHandCard {
                handle: card.handle.0,
                definition: card.definition.index(),
                perpetual: super::encode_record(&card.perpetual)?,
            })
        })
        .collect()
}

pub(super) fn encode_hands(
    cards: &[SemanticVisibleHandCard],
) -> Wired<Vec<proto::VisibleOtherHandCard>> {
    cards
        .iter()
        .map(|card| {
            Ok(proto::VisibleOtherHandCard {
                handle: card.handle.0,
                definition: card.definition.index(),
                owner: card.owner.0,
                perpetual: super::encode_record(&card.perpetual)?,
            })
        })
        .collect()
}

pub(super) fn encode_outside_inventory(cards: &[CardDefId]) -> Vec<u32> {
    cards.iter().map(|definition| definition.index()).collect()
}

pub(super) fn decode_outside_inventory(
    cards: Vec<u32>,
    pack: &CardPack,
    viewer: u32,
    players: &[proto::Player],
) -> Wired<Vec<CardDefId>> {
    let expected_count = players
        .iter()
        .find(|player| player.id == viewer)
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidDomain, "graph.viewer"))?
        .outside_game as usize;
    if cards.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.recipient_outside_game",
        ));
    }
    if cards.len() != expected_count {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.recipient_outside_game",
        ));
    }
    let definitions = cards
        .into_iter()
        .map(|index| definition(pack, index, "graph.recipient_outside_game"))
        .collect::<Wired<Vec<_>>>()?;
    if !definitions.is_sorted() {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.recipient_outside_game",
        ));
    }
    Ok(definitions)
}

pub(super) fn decode_recipient_hand(
    cards: Vec<proto::VisibleHandCard>,
    pack: &CardPack,
) -> Wired<Vec<SemanticHandCard>> {
    let hand = cards
        .into_iter()
        .map(|card| {
            let definition = CardDefId::from_index(card.definition);
            if pack.catalog().card(definition).is_none() {
                return Err(WireError::new(
                    WireErrorKind::InvalidContentReference,
                    "graph.recipient_hand",
                ));
            }
            Ok(SemanticHandCard {
                handle: AnalysisHandle(nonzero(card.handle, "graph.recipient_hand")?),
                definition,
                perpetual: super::decode_record(card.perpetual, "graph.recipient_hand.perpetual")?,
            })
        })
        .collect::<Wired<Vec<_>>>()?;
    validate_order(&hand, &[])?;
    Ok(hand)
}

pub(super) fn decode_revealed(
    card: Option<proto::RevealedDrawCard>,
    pack: &CardPack,
) -> Wired<Option<SemanticRevealedDrawCard>> {
    card.map(|card| {
        decode_library_card(
            card,
            pack,
            "graph.revealed_draw.handle",
            "graph.revealed_draw.definition",
        )
    })
    .transpose()
}

pub(super) fn decode_prior_revealed(
    cards: Vec<proto::RevealedDrawCard>,
    pack: &CardPack,
) -> Wired<Vec<SemanticRevealedDrawCard>> {
    decode_library_cards(
        cards,
        pack,
        "graph.prior_revealed_draws.handle",
        "graph.prior_revealed_draws.definition",
    )
}

pub(super) fn decode_visible_library(
    cards: Vec<proto::RevealedDrawCard>,
    pack: &CardPack,
) -> Wired<Vec<SemanticRevealedDrawCard>> {
    decode_library_cards(
        cards,
        pack,
        "graph.visible_library.handle",
        "graph.visible_library.definition",
    )
}

fn decode_library_cards(
    cards: Vec<proto::RevealedDrawCard>,
    pack: &CardPack,
    handle_field: &'static str,
    definition_field: &'static str,
) -> Wired<Vec<SemanticRevealedDrawCard>> {
    cards
        .into_iter()
        .map(|card| decode_library_card(card, pack, handle_field, definition_field))
        .collect()
}

fn decode_library_card(
    card: proto::RevealedDrawCard,
    pack: &CardPack,
    handle_field: &'static str,
    definition_field: &'static str,
) -> Wired<SemanticRevealedDrawCard> {
    Ok(SemanticRevealedDrawCard {
        handle: AnalysisHandle(nonzero(card.handle, handle_field)?),
        definition: definition(pack, card.definition, definition_field)?,
        owner: PlayerId(card.owner),
        depth: card.depth,
        perpetual: super::decode_record(card.perpetual, "graph.library_card.perpetual")?,
    })
}

pub(super) fn decode_hands(
    cards: Vec<proto::VisibleOtherHandCard>,
    pack: &CardPack,
) -> Wired<Vec<SemanticVisibleHandCard>> {
    let hands = cards
        .into_iter()
        .map(|card| {
            Ok(SemanticVisibleHandCard {
                handle: AnalysisHandle(nonzero(card.handle, "graph.visible_other_hands.handle")?),
                definition: definition(
                    pack,
                    card.definition,
                    "graph.visible_other_hands.definition",
                )?,
                owner: PlayerId(card.owner),
                perpetual: super::decode_record(
                    card.perpetual,
                    "graph.visible_other_hands.perpetual",
                )?,
            })
        })
        .collect::<Wired<Vec<_>>>()?;
    validate_order(&[], &hands)?;
    Ok(hands)
}

fn definition(pack: &CardPack, index: u32, field: &'static str) -> Wired<CardDefId> {
    let card = CardDefId::from_index(index);
    pack.catalog()
        .card(card)
        .map(|_| card)
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidContentReference, field))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_other_hand_rows_require_owner_handle_order() {
        let pack = crate::wire::recipient_test_games::pack();
        let definition = pack.id_for_name("Forest").expect("Forest").index();
        let rows = vec![
            proto::VisibleOtherHandCard {
                handle: 2,
                definition,
                owner: 2,
                perpetual: Vec::new(),
            },
            proto::VisibleOtherHandCard {
                handle: 5,
                definition,
                owner: 2,
                perpetual: Vec::new(),
            },
        ];
        assert!(decode_hands(rows.clone(), &pack).is_ok());
        let mut reversed = rows;
        reversed.reverse();
        assert!(matches!(
            decode_hands(reversed, &pack),
            Err(WireError {
                kind: WireErrorKind::InvalidDomain,
                ..
            })
        ));
    }
}
