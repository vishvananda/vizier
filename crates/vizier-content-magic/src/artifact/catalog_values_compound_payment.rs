use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id};

pub(super) fn encode(
    encoder: &mut Encoder,
    cost: crate::CostExprId,
    counter: crate::CounterKind,
    life: u16,
) {
    encoder.u8(16);
    encode_id(encoder, cost);
    encoder.u8(super::super::counter_kind_tag(counter));
    encoder.u16(life);
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<crate::ResolutionPaymentCost, ArtifactError> {
    Ok(crate::ResolutionPaymentCost::PerSourceCounterAndLife {
        cost: decode_id(decoder)?,
        counter: super::super::decode_counter_kind(decoder.u8()?)?,
        life: decoder.u16()?,
    })
}
