#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::{WireError, decode_player, encode_player, required};
use crate::state::{DrawInstruction, DrawObservation};

pub(super) fn encode(draw: DrawInstruction) -> private::EvaluationDraw {
    let DrawInstruction {
        player,
        count,
        observation,
    } = draw;
    private::EvaluationDraw {
        player: Some(encode_player(player)),
        count,
        observation: observation.map(|observation| private::DrawObservation {
            kind: Some(match observation {
                DrawObservation::RevealOnly => private::draw_observation::Kind::RevealOnly(true),
                DrawObservation::RetainCard => private::draw_observation::Kind::RetainCard(true),
                DrawObservation::RevealAndDiscardUnlessCardTypes {
                    allowed_type_mask,
                    discard_nonmatching,
                } => private::draw_observation::Kind::RevealAndDiscardUnlessCardTypes(
                    private::DrawRevealAndDiscardUnlessCardTypes {
                        allowed_type_mask: u32::from(allowed_type_mask),
                        discard_nonmatching,
                    },
                ),
            }),
        }),
    }
}

pub(super) fn decode(draw: private::EvaluationDraw) -> Result<DrawInstruction, WireError> {
    let observation = draw
        .observation
        .map(|value| {
            Ok(match required(value.kind, "evaluation.draw.observation")? {
                private::draw_observation::Kind::RevealOnly(true) => DrawObservation::RevealOnly,
                private::draw_observation::Kind::RetainCard(true) => DrawObservation::RetainCard,
                private::draw_observation::Kind::RevealOnly(false)
                | private::draw_observation::Kind::RetainCard(false) => {
                    return Err(super::invalid());
                }
                private::draw_observation::Kind::RevealAndDiscardUnlessCardTypes(value) => {
                    DrawObservation::RevealAndDiscardUnlessCardTypes {
                        allowed_type_mask: u8::try_from(value.allowed_type_mask)
                            .map_err(|_| super::invalid())?,
                        discard_nonmatching: value.discard_nonmatching,
                    }
                }
            })
        })
        .transpose()?;
    if draw.count <= 0 {
        return Err(super::invalid());
    }
    Ok(DrawInstruction {
        player: decode_player(required(draw.player, "evaluation.draw.player")?),
        count: draw.count,
        observation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_draw_observation_requires_an_affirmative_tag() {
        use prost::Message;

        let draw = DrawInstruction {
            player: vizier_core::PlayerId(1),
            count: 3,
            observation: Some(DrawObservation::RetainCard),
        };
        assert_eq!(decode(encode(draw)).unwrap(), draw);
        let mut encoded = encode(draw);
        encoded.observation.as_mut().unwrap().kind =
            Some(private::draw_observation::Kind::RetainCard(false));
        assert!(decode(encoded).is_err());
        encoded.observation = Some(private::DrawObservation::decode(&[0x7a, 0][..]).unwrap());
        assert!(decode(encoded).is_err());
    }

    #[test]
    fn evaluated_draw_codec_requires_a_recipient_positive_count_and_bounded_observation() {
        let request = DrawInstruction {
            player: vizier_core::PlayerId(2),
            count: 1,
            observation: Some(DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask: 16,
                discard_nonmatching: false,
            }),
        };
        let encoded = encode(request);
        assert_eq!(decode(encoded).unwrap(), request);
        for field in 0..5 {
            let mut invalid = encoded;
            match field {
                0 => invalid.player = None,
                1 => invalid.count = 0,
                2 => invalid.count = -1,
                3 => invalid.observation.as_mut().unwrap().kind = None,
                4 => {
                    let Some(private::draw_observation::Kind::RevealAndDiscardUnlessCardTypes(
                        value,
                    )) = &mut invalid.observation.as_mut().unwrap().kind
                    else {
                        unreachable!()
                    };
                    value.allowed_type_mask = 256;
                }
                _ => unreachable!(),
            }
            assert!(decode(invalid).is_err(), "invalid request field {field}");
        }
        let plain = DrawInstruction {
            count: 2,
            observation: None,
            ..request
        };
        assert_eq!(decode(encode(plain)).unwrap(), plain);
    }
}
