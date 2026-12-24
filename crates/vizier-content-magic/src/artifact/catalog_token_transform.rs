//! Optional typed token-face relationships appended to the catalog tail.
use super::{ArtifactError, Decoder, Encoder};
use crate::TokenDefinition;

pub(super) fn encode(
    encoder: &mut Encoder,
    tokens: &crate::CatalogTable<TokenDefinition>,
    followed: bool,
) -> Result<(), ArtifactError> {
    if followed || tokens.iter().any(|token| token.transform_into.is_some()) {
        super::encode_vec(encoder, tokens, |encoder, token| {
            encoder.bool(token.transform_into.is_some());
            if let Some(back) = token.transform_into {
                super::encode_id(encoder, back);
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    tokens: &mut [TokenDefinition],
) -> Result<(), ArtifactError> {
    if decoder.remaining() == 0 {
        return Ok(());
    }
    let backs = decoder.vec(|decoder| decoder.option(super::decode_id))?;
    if backs.len() != tokens.len() {
        return Err(ArtifactError::InvalidReference);
    }
    for (token, back) in tokens.iter_mut().zip(backs) {
        token.transform_into = back;
    }
    validate_rows(tokens.iter(), |index| tokens.get(index))
}

pub(super) fn validate(tokens: &crate::CatalogTable<TokenDefinition>) -> Result<(), ArtifactError> {
    validate_rows(tokens.iter(), |index| tokens.get(index))
}
fn validate_rows<'a>(
    tokens: impl IntoIterator<Item = &'a TokenDefinition>,
    get: impl Fn(usize) -> Option<&'a TokenDefinition>,
) -> Result<(), ArtifactError> {
    for token in tokens {
        let mut next = token.transform_into;
        let mut depth = 0;
        while let Some(id) = next {
            depth += 1;
            if depth >= 16 || id == token.id {
                return Err(ArtifactError::InvalidReference);
            }
            next = get(id.index() as usize)
                .ok_or(ArtifactError::InvalidReference)?
                .transform_into;
        }
    }
    Ok(())
}
