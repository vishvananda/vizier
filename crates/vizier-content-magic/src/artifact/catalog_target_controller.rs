#![forbid(clippy::wildcard_enum_match_arm)]

use super::{ArtifactError, Decoder, Encoder, unknown};
use crate::{BasicLandType, TargetControllerRelation};

pub(super) fn encode(encoder: &mut Encoder, relation: TargetControllerRelation) {
    match relation {
        TargetControllerRelation::Any => encoder.u8(1),
        TargetControllerRelation::SourceController => encoder.u8(2),
        TargetControllerRelation::OpponentOfSourceController => encoder.u8(3),
        TargetControllerRelation::NotSourceController => encoder.u8(5),
        TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            encoder.u8(4);
            encoder.u8(land_type.runtime_bit());
        }
    }
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<TargetControllerRelation, ArtifactError> {
    Ok(match decoder.u8()? {
        1 => TargetControllerRelation::Any,
        2 => TargetControllerRelation::SourceController,
        3 => TargetControllerRelation::OpponentOfSourceController,
        4 => {
            let bit = decoder.u8()?;
            let land_type = BasicLandType::ALL
                .into_iter()
                .find(|land_type| land_type.runtime_bit() == bit)
                .ok_or_else(|| unknown("basic land type", bit))?;
            TargetControllerRelation::ControllerControlsBasicLand(land_type)
        }
        5 => TargetControllerRelation::NotSourceController,
        value => return Err(unknown("target controller relation", value)),
    })
}
