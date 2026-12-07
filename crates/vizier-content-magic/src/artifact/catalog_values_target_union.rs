use super::{ArtifactError, Encoder, encode_ids};

pub(super) fn encode(
    encoder: &mut Encoder,
    card_types: &[crate::CardTypeId],
    subtypes: &[crate::SubtypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(68);
    encode_ids(encoder, card_types)?;
    encode_ids(encoder, subtypes)?;
    Ok(())
}

pub(super) fn encode_permanent_types(
    encoder: &mut Encoder,
    card_types: &[crate::CardTypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(6);
    encode_ids(encoder, card_types)
}

pub(super) fn encode_permanent_subtypes(
    encoder: &mut Encoder,
    subtypes: &[crate::SubtypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(12);
    encode_ids(encoder, subtypes)
}

pub(super) fn encode_without_subtypes(
    encoder: &mut Encoder,
    subtypes: &[crate::SubtypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(15);
    encode_ids(encoder, subtypes)
}
