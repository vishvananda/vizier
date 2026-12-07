//! Additive encoding of blight's exact retained payer and counter quantity.
use super::{WireError, decode_player, encode_player, required};
use crate::state::BlightInstruction;
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(request: BlightInstruction) -> private::EvaluationBlight {
    private::EvaluationBlight {
        controller: Some(encode_player(request.controller)),
        amount: u32::from(request.amount),
    }
}

pub(super) fn decode(request: private::EvaluationBlight) -> Result<BlightInstruction, WireError> {
    let amount = u16::try_from(request.amount)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or_else(super::super::invalid)?;
    Ok(BlightInstruction {
        controller: decode_player(required(
            request.controller,
            "evaluation.blight.controller",
        )?),
        amount,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use prost::Message;
    use vizier_core::PlayerId;
    pub(crate) fn blight_request_round_trips_and_refuses_invalid_counts() {
        for amount in [1, 2, u16::MAX] {
            let expected = BlightInstruction {
                controller: PlayerId(1),
                amount,
            };
            let wire = encode(expected);
            let wire =
                private::EvaluationBlight::decode(wire.encode_to_vec().as_slice()).expect("wire");
            assert_eq!(decode(wire).expect("request"), expected);
        }
        for amount in [0, u32::from(u16::MAX) + 1, u32::MAX] {
            assert!(
                decode(private::EvaluationBlight {
                    controller: Some(encode_player(PlayerId(1))),
                    amount
                })
                .is_err()
            );
        }
        assert!(
            decode(private::EvaluationBlight {
                controller: None,
                amount: 1
            })
            .is_err()
        );
    }
}
