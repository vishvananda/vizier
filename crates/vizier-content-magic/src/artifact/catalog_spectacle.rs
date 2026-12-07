//! An opt-in catalog extension preserves catalogs without spectacle byte for byte.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition, decode_id, encode_id};
const MARKER: u32 = 0xCA7A_01BC;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.spectacle_cost.is_some());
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
        encoder.option(face.spectacle_cost.as_ref(), |encoder, spectacle_cost| {
            encode_id(encoder, *spectacle_cost);
            Ok(())
        })?;
        encoder.option(face.spectacle_ordinal.as_ref(), |encoder, ordinal| {
            encoder.u32(*ordinal);
            Ok(())
        })
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let costs =
        decoder.vec(|decoder| Ok((decoder.option(decode_id)?, decoder.option(Decoder::u32)?)))?;
    if costs.len() != faces.len() || costs.iter().all(|(cost, _)| cost.is_none()) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, (spectacle_cost, ordinal)) in faces.iter_mut().zip(costs) {
        if spectacle_cost.is_none() && ordinal.is_some() {
            return Err(ArtifactError::InvalidReference);
        }
        face.spectacle_cost = spectacle_cost;
        face.spectacle_ordinal = ordinal;
    }
    Ok(())
}
