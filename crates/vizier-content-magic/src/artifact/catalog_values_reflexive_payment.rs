use super::super::{ArtifactError, Decoder, Encoder};
use crate::ResolutionPaymentCost;

pub(super) fn encode(encoder: &mut Encoder, cost: &ResolutionPaymentCost) {
    match cost {
        ResolutionPaymentCost::PlayerCounters {
            counter,
            minimum,
            reflexive_ordinal,
        } => {
            encoder.u8(23);
            encoder.u8(super::super::counter_kind_tag(*counter));
            encoder.u16(*minimum);
            encoder.u32(*reflexive_ordinal);
        }
        ResolutionPaymentCost::CollectEvidence {
            minimum_mana_value,
            reflexive_ordinal,
        } => {
            encoder.u8(21);
            encoder.u16(*minimum_mana_value);
            encoder.bool(reflexive_ordinal.is_some());
            if let Some(ordinal) = reflexive_ordinal {
                encoder.u32(*ordinal);
            }
        }
        _ => unreachable!("reflexive cost dispatch"),
    }
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    tag: u8,
) -> Result<ResolutionPaymentCost, ArtifactError> {
    Ok(match tag {
        23 => ResolutionPaymentCost::PlayerCounters {
            counter: super::super::decode_counter_kind(decoder.u8()?)?,
            minimum: decoder.u16()?,
            reflexive_ordinal: decoder.u32()?,
        },
        21 => ResolutionPaymentCost::CollectEvidence {
            minimum_mana_value: decoder.u16()?,
            reflexive_ordinal: if decoder.bool()? {
                Some(decoder.u32()?)
            } else {
                None
            },
        },
        tag => return Err(super::super::unknown("reflexive payment cost", tag)),
    })
}
