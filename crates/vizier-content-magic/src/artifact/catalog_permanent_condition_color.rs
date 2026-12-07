use crate::{ManaColor, PermanentSetColor, PermanentSetQuantifier};

use super::super::{ArtifactError, Decoder, Encoder, values};

pub(super) fn encode_counted(
    encoder: &mut Encoder,
    color: PermanentSetColor,
) -> Result<(), ArtifactError> {
    match color {
        PermanentSetColor::Constant(color) => {
            encoder.u8(1);
            encoder.u8(values::mana_color_tag(color));
        }
        PermanentSetColor::SourceChosenColor { slot } => {
            encoder.u8(2);
            encoder.u16(slot);
        }
        PermanentSetColor::AnyOfTwo(first, second) => {
            validate_pair(first, second)?;
            encoder.u8(3);
            encoder.u8(values::mana_color_tag(first));
            encoder.u8(values::mana_color_tag(second));
        }
    }
    Ok(())
}

pub(super) fn encode_for_quantifier(
    encoder: &mut Encoder,
    color: PermanentSetColor,
    quantifier: PermanentSetQuantifier,
) -> Result<(), ArtifactError> {
    match (color, quantifier) {
        (PermanentSetColor::Constant(color), PermanentSetQuantifier::AnyPermanent) => {
            encoder.u8(1);
            encoder.u8(values::mana_color_tag(color));
        }
        (PermanentSetColor::SourceChosenColor { slot }, PermanentSetQuantifier::AnyPermanent) => {
            encoder.u8(2);
            encoder.u16(slot);
        }
        (PermanentSetColor::AnyOfTwo(first, second), PermanentSetQuantifier::AnyPermanent) => {
            validate_pair(first, second)?;
            encoder.u8(21);
            encoder.u8(values::mana_color_tag(first));
            encoder.u8(values::mana_color_tag(second));
        }
        (PermanentSetColor::Constant(color), PermanentSetQuantifier::UniqueMostCommonColor) => {
            encoder.u8(3);
            encoder.u8(values::mana_color_tag(color));
        }
        (
            PermanentSetColor::SourceChosenColor { slot },
            PermanentSetQuantifier::UniqueMostCommonColor,
        ) => {
            encoder.u8(4);
            encoder.u16(slot);
        }
        _ => return Err(ArtifactError::InvalidReference),
    }
    Ok(())
}

pub(super) fn decode_any_of_two(
    decoder: &mut Decoder<'_>,
) -> Result<PermanentSetColor, ArtifactError> {
    let first = values::decode_mana_color(decoder.u8()?)?;
    let second = values::decode_mana_color(decoder.u8()?)?;
    validate_pair(first, second)?;
    Ok(PermanentSetColor::AnyOfTwo(first, second))
}

fn validate_pair(first: ManaColor, second: ManaColor) -> Result<(), ArtifactError> {
    if first == second || first == ManaColor::Colorless || second == ManaColor::Colorless {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}
