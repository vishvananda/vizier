//! Opt-in face permission to cast from the graveyard for an additional discard.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition};

const MARKER: u32 = 0xCA7A_01C9;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces
        .iter()
        .any(|face| face.graveyard_discard_permission.is_some());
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
        encoder.u8(face
            .graveyard_discard_permission
            .map_or(0, |count| count as u8));
        Ok(())
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let permissions = decoder.vec(|decoder| {
        Ok(match decoder.u8()? {
            0 => None,
            1 => Some(crate::GraveyardDiscard::One),
            2 => Some(crate::GraveyardDiscard::Two),
            _ => return Err(ArtifactError::InvalidReference),
        })
    })?;
    if permissions.len() != faces.len() || permissions.iter().all(Option::is_none) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, permission) in faces.iter_mut().zip(permissions) {
        face.graveyard_discard_permission = permission;
    }
    Ok(())
}
