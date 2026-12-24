//! An opt-in catalog extension for flashback costs with parts other than mana
//! (rules 702.34a and 118.9). Catalogs without one keep their bytes.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition};

const MARKER: u32 = 0xCA7A_01D1;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces
        .iter()
        .any(|face| !face.flashback_additional_costs.is_empty());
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
        super::encode_vec(
            encoder,
            &face.flashback_additional_costs,
            super::additional_cost::encode,
        )
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let costs = decoder.vec(|decoder| decoder.vec(super::additional_cost::decode))?;
    if costs.len() != faces.len() || costs.iter().all(Vec::is_empty) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, costs) in faces.iter_mut().zip(costs) {
        face.flashback_additional_costs = costs;
    }
    Ok(())
}
