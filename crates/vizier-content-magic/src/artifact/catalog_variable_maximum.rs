use super::{ArtifactError, Decoder, Encoder, unknown};
use crate::VariableMaximum;

pub(super) fn encode(encoder: &mut Encoder, maximum: VariableMaximum) {
    encoder.u8(match maximum {
        VariableMaximum::ControlledSnowLands => 1,
        VariableMaximum::GreatestControlledToughness => 2,
    });
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<VariableMaximum, ArtifactError> {
    match decoder.u8()? {
        1 => Ok(VariableMaximum::ControlledSnowLands),
        2 => Ok(VariableMaximum::GreatestControlledToughness),
        tag => Err(unknown("variable maximum", tag)),
    }
}
