use super::{ArtifactError, Decoder, Encoder};
use crate::ResolutionPaymentCost;

pub(super) fn encode(encoder: &mut Encoder, cost: &ResolutionPaymentCost) {
    let ResolutionPaymentCost::PerSourceCounterPlacement {
        counter,
        placed_counter,
        amount,
    } = cost
    else {
        unreachable!("counter-placement codec called for wrong cost")
    };
    encoder.u8(20);
    encoder.u8(super::super::counter_kind_tag(*counter));
    encoder.u8(super::super::counter_kind_tag(*placed_counter));
    encoder.u16(*amount);
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<ResolutionPaymentCost, ArtifactError> {
    Ok(ResolutionPaymentCost::PerSourceCounterPlacement {
        counter: super::super::decode_counter_kind(decoder.u8()?)?,
        placed_counter: super::super::decode_counter_kind(decoder.u8()?)?,
        amount: decoder.u16()?,
    })
}
