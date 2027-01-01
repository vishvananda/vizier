#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{ArtifactError, Decoder};
use crate::ResolutionPaymentCost;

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
        21 | 31 => ResolutionPaymentCost::CollectEvidence {
            exile_event_card: tag == 31,
            minimum_mana_value: decoder.u16()?,
            reflexive_ordinal: if decoder.bool()? {
                if tag == 31 {
                    return Err(ArtifactError::InvalidReference);
                }
                Some(decoder.u32()?)
            } else {
                None
            },
        },
        tag => return Err(super::super::unknown("reflexive payment cost", tag)),
    })
}
