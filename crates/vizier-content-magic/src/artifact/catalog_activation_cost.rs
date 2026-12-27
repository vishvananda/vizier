//! The generic mana an activated ability's own text adds to or takes from
//! its total cost.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    ArtifactError, Decoder, Encoder, counter_kind_tag, decode_counter_kind, decode_id, encode_id,
    unknown,
};
use crate::{
    ActivationCostAdjustment, ActivationCostCount, ActivationCostDirection, ActivationTargetNumber,
};

pub(super) fn encode(encoder: &mut Encoder, value: ActivationCostAdjustment) {
    encode_id(encoder, value.program);
    match value.count {
        ActivationCostCount::Condition => encoder.u8(1),
        ActivationCostCount::Register(register) => {
            encoder.u8(2);
            encoder.u16(register);
        }
        ActivationCostCount::OfTarget(number) => match number {
            ActivationTargetNumber::Power => encoder.u8(3),
            ActivationTargetNumber::ColorCount => encoder.u8(4),
            ActivationTargetNumber::Counters(counter) => {
                encoder.u8(5);
                encoder.u8(counter_kind_tag(counter));
            }
        },
    }
    encoder.u32(value.per);
    encoder.u8(match value.direction {
        ActivationCostDirection::Increase => 1,
        ActivationCostDirection::Reduction => 2,
    });
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<ActivationCostAdjustment, ArtifactError> {
    let program = decode_id(decoder)?;
    let count = match decoder.u8()? {
        1 => ActivationCostCount::Condition,
        2 => ActivationCostCount::Register(decoder.u16()?),
        3 => ActivationCostCount::OfTarget(ActivationTargetNumber::Power),
        4 => ActivationCostCount::OfTarget(ActivationTargetNumber::ColorCount),
        5 => ActivationCostCount::OfTarget(ActivationTargetNumber::Counters(decode_counter_kind(
            decoder.u8()?,
        )?)),
        tag => return Err(unknown("activation cost count", tag)),
    };
    let per = decoder.u32()?;
    let direction = match decoder.u8()? {
        1 => ActivationCostDirection::Increase,
        2 => ActivationCostDirection::Reduction,
        tag => return Err(unknown("activation cost direction", tag)),
    };
    Ok(ActivationCostAdjustment {
        program,
        count,
        per,
        direction,
    })
}
