//! An opt-in catalog extension preserves catalogs without escape byte for byte.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition, decode_id, encode_id};
const MARKER: u32 = 0xCA7A_01A7;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.escape.is_some());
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
        encoder.option(face.escape.as_ref(), |encoder, escape| {
            encode_id(encoder, escape.cost);
            encoder.u16(escape.exile_count);
            Ok(())
        })
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let costs = decoder.vec(|decoder| {
        decoder.option(|decoder| {
            Ok(crate::EscapeDefinition {
                cost: decode_id(decoder)?,
                exile_count: decoder.u16()?,
            })
        })
    })?;
    if costs.len() != faces.len() || costs.iter().all(Option::is_none) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, escape) in faces.iter_mut().zip(costs) {
        face.escape = escape;
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_escape_tests.rs"]
pub(super) mod tests;
