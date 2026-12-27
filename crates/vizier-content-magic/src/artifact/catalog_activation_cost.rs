//! The generic mana an activated ability's own text adds to or takes from
//! its total cost.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    ArtifactError, Decoder, Encoder, counter_kind_tag, decode_counter_kind, decode_id, encode_id,
    unknown,
};
use crate::{
    ActivationCostAdjustment, ActivationCostCount, ActivationCostDirection, ActivationTargetNumber,
    ColoredCostReduction,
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
    encoder.u8(match (value.direction, value.colored) {
        (ActivationCostDirection::Increase, _) => 1,
        (ActivationCostDirection::Reduction, None) => 2,
        (ActivationCostDirection::Reduction, Some(_)) => 3,
    });
    if let Some(colored) = value.colored {
        for units in colored.units {
            encoder.u8(units);
        }
        encoder.u8(u8::from(colored.spills_into_generic));
    }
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
    let (direction, colored) = match decoder.u8()? {
        1 => (ActivationCostDirection::Increase, None),
        2 => (ActivationCostDirection::Reduction, None),
        3 => {
            let mut units = [0; 5];
            for place in &mut units {
                *place = decoder.u8()?;
            }
            let spills_into_generic = match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown("activation cost spill", tag)),
            };
            (
                ActivationCostDirection::Reduction,
                Some(ColoredCostReduction {
                    units,
                    spills_into_generic,
                }),
            )
        }
        tag => return Err(unknown("activation cost direction", tag)),
    };
    Ok(ActivationCostAdjustment {
        program,
        count,
        per,
        colored,
        direction,
    })
}
