//! The generic mana an activated ability's own text adds to or takes from
//! its total cost.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id, unknown};
use crate::{ActivationCostAdjustment, ActivationCostCount, ActivationCostDirection};

pub(super) fn encode(encoder: &mut Encoder, value: ActivationCostAdjustment) {
    encode_id(encoder, value.program);
    match value.count {
        ActivationCostCount::Condition => encoder.u8(1),
        ActivationCostCount::Register(register) => {
            encoder.u8(2);
            encoder.u16(register);
        }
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
