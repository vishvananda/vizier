use super::{
    ArtifactError,
    codec::{Decoder, Encoder},
};
use crate::LocalCardId;

pub(super) fn encode(
    encoder: &mut Encoder,
    local: Option<&LocalCardId>,
) -> Result<(), ArtifactError> {
    encoder.bool(local.is_some());
    if let Some(local) = local {
        if !local.is_valid() {
            return Err(ArtifactError::InvalidReference);
        }
        encoder.string(&local.namespace)?;
        encoder.string(&local.card)?;
        encoder.u32(local.revision);
    }
    Ok(())
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<Option<LocalCardId>, ArtifactError> {
    decoder.option(|decoder| {
        let local = LocalCardId {
            namespace: decoder.string()?,
            card: decoder.string()?,
            revision: decoder.u32()?,
        };
        if !local.is_valid() {
            return Err(ArtifactError::InvalidReference);
        }
        Ok(local)
    })
}
