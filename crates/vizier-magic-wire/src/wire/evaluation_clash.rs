//! Checkpoint encoding for revealed clash facts and uncommitted placement answers.
use super::super::super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{ClashCard, ClashInstruction};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(request: &ClashInstruction) -> private::EvaluationClash {
    private::EvaluationClash {
        controller: Some(encode_player(request.controller)),
        repeat_process: request.repeat_process,
        opponent: request.opponent.map(encode_player),
        revealed: request.revealed,
        cards: request
            .cards
            .iter()
            .map(|card| private::EvaluationClashCard {
                player: Some(encode_player(card.player)),
                object: Some(encode_object_id(card.object)),
                mana_value: card.mana_value,
                bottom: card.bottom,
            })
            .collect(),
    }
}

pub(super) fn decode(request: private::EvaluationClash) -> Result<ClashInstruction, WireError> {
    if request.cards.len() > 2 || (!request.revealed && !request.cards.is_empty()) {
        return Err(super::super::invalid());
    }
    Ok(ClashInstruction {
        controller: decode_player(required(request.controller, "clash.controller")?),
        repeat_process: request.repeat_process,
        opponent: request.opponent.map(decode_player),
        revealed: request.revealed,
        cards: request
            .cards
            .into_iter()
            .map(|card| {
                if card.mana_value < 0 {
                    return Err(super::super::invalid());
                }
                Ok(ClashCard {
                    player: decode_player(required(card.player, "clash.card.player")?),
                    object: decode_object_id(required(card.object, "clash.card.object")?)?,
                    mana_value: card.mana_value,
                    bottom: card.bottom,
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_core::{ObjectId, PlayerId};
    pub(crate) fn clash_reveals_and_placement_answers_round_trip() {
        for bottom in [None, Some(false), Some(true)] {
            let request = ClashInstruction {
                controller: PlayerId(1),
                repeat_process: true,
                opponent: Some(PlayerId(2)),
                revealed: true,
                cards: vec![ClashCard {
                    player: PlayerId(1),
                    object: ObjectId::from_parts(7, 1),
                    mana_value: 4,
                    bottom,
                }],
            };
            assert_eq!(decode(encode(&request)).unwrap(), request);
        }
    }
    pub(crate) fn clash_decode_refuses_unrevealed_cards_and_negative_mana_value() {
        let request = ClashInstruction {
            controller: PlayerId(1),
            repeat_process: false,
            opponent: Some(PlayerId(2)),
            revealed: false,
            cards: vec![ClashCard {
                player: PlayerId(1),
                object: ObjectId::from_parts(7, 1),
                mana_value: 4,
                bottom: None,
            }],
        };
        assert!(decode(encode(&request)).is_err());
        let mut request = request;
        request.revealed = true;
        request.cards[0].mana_value = -1;
        assert!(decode(encode(&request)).is_err());
    }
}
