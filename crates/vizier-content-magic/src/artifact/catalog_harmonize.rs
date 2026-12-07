//! An opt-in catalog extension preserves catalogs without harmonize byte for byte.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition, decode_id, encode_id};
const MARKER: u32 = 0xCA7A_01D0;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.harmonize_cost.is_some());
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
        encoder.option(face.harmonize_cost.as_ref(), |encoder, harmonize| {
            encode_id(encoder, *harmonize);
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
    for (face, harmonize) in faces.iter_mut().zip(costs) {
        face.harmonize_cost = harmonize;
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_harmonize_tests.rs"]
pub(crate) mod tests;
