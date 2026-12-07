//! Opt-in face permission to cast from the graveyard for an additional discard.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition};

const MARKER: u32 = 0xCA7A_01C9;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.graveyard_discard_permission);
    if present {
        encoder.u32(MARKER);
    }
    present
}

pub(super) fn decode_header<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<(bool, &'a [u8]), ArtifactError> {
    if bytes.get(..4) == Some(MARKER.to_le_bytes().as_slice()) {
        decoder.u32()?;
        Ok((true, &bytes[4..]))
    } else {
        Ok((false, bytes))
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> Result<(), ArtifactError> {
    super::encode_vec(encoder, faces, |encoder, face| {
        encoder.bool(face.graveyard_discard_permission);
        Ok(())
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let permissions = decoder.vec(Decoder::bool)?;
    if permissions.len() != faces.len() || permissions.iter().all(|permission| !permission) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, permission) in faces.iter_mut().zip(permissions) {
        face.graveyard_discard_permission = permission;
    }
    Ok(())
}
