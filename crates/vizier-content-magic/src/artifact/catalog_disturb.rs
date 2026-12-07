//! An opt-in catalog extension preserves catalogs without disturb byte for byte.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition, decode_id, encode_id};
const MARKER: u32 = 0xCA7A_01AB;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.disturb_cost.is_some());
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
        encoder.option(face.disturb_cost.as_ref(), |encoder, disturb| {
            encode_id(encoder, *disturb);
            Ok(())
        })
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let costs = decoder.vec(|decoder| decoder.option(|decoder| decode_id(decoder)))?;
    if costs.len() != faces.len() || costs.iter().all(Option::is_none) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, disturb) in faces.iter_mut().zip(costs) {
        face.disturb_cost = disturb;
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_disturb_tests.rs"]
pub(crate) mod tests;
