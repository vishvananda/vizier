use crate::ExpansionCode;

use super::{ArtifactError, Decoder, Encoder};

pub(super) fn encode_expansion_codes(
    encoder: &mut Encoder,
    values: &[ExpansionCode],
) -> Result<(), ArtifactError> {
    encoder.len(values.len())?;
    for value in values {
        encoder.u64(value.raw());
    }
    Ok(())
}

pub(super) fn decode_expansion_codes(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<ExpansionCode>, ArtifactError> {
    decoder.vec(|decoder| {
        ExpansionCode::from_raw(decoder.u64()?).map_err(|_| ArtifactError::InvalidReference)
    })
}

pub(super) fn validate_expansion_codes(values: &[ExpansionCode]) -> Result<(), ArtifactError> {
    if values.windows(2).any(|pair| pair[0] >= pair[1]) {
        Err(ArtifactError::InvalidReference)
    } else {
        Ok(())
    }
}
