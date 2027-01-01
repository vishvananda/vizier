//! An opt-in catalog extension preserves catalogs without freerunning byte for byte.
use super::{ArtifactError, Decoder, Encoder, FaceDefinition, decode_id, encode_id};
const MARKER: u32 = 0xCA7A_01BB;
const PARTS_MARKER: u32 = 0xCA7A_01F9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Mana,
    WithParts,
}

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> Option<Format> {
    if !faces.iter().any(|face| face.freerunning_cost.is_some()) {
        return None;
    }
    if faces
        .iter()
        .any(|face| !face.freerunning_additional_costs.is_empty())
    {
        encoder.u32(PARTS_MARKER);
        Some(Format::WithParts)
    } else {
        encoder.u32(MARKER);
        Some(Format::Mana)
    }
}

pub(super) fn decode_header<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<(Option<Format>, &'a [u8]), ArtifactError> {
    let format = if bytes.get(..4) == Some(MARKER.to_le_bytes().as_slice()) {
        Format::Mana
    } else if bytes.get(..4) == Some(PARTS_MARKER.to_le_bytes().as_slice()) {
        Format::WithParts
    } else {
        return Ok((None, bytes));
    };
    decoder.u32()?;
    Ok((Some(format), &bytes[4..]))
}

pub(super) fn encode(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
    format: Format,
) -> Result<(), ArtifactError> {
    super::encode_vec(encoder, faces, |encoder, face| {
        encoder.option(
            face.freerunning_cost.as_ref(),
            |encoder, freerunning_cost| {
                encode_id(encoder, *freerunning_cost);
                Ok(())
            },
        )?;
        encoder.option(face.freerunning_ordinal.as_ref(), |encoder, ordinal| {
            encoder.u32(*ordinal);
            Ok(())
        })?;
        if format == Format::WithParts {
            super::encode_vec(
                encoder,
                &face.freerunning_additional_costs,
                super::additional_cost::encode,
            )?;
        }
        Ok(())
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
    format: Format,
) -> Result<(), ArtifactError> {
    let costs = decoder.vec(|decoder| {
        let mana = decoder.option(decode_id)?;
        let ordinal = decoder.option(Decoder::u32)?;
        let parts = match format {
            Format::Mana => Vec::new(),
            Format::WithParts => decoder.vec(super::additional_cost::decode)?,
        };
        Ok((mana, ordinal, parts))
    })?;
    if costs.len() != faces.len()
        || costs.iter().all(|(cost, _, _)| cost.is_none())
        || (format == Format::WithParts && costs.iter().all(|(_, _, parts)| parts.is_empty()))
    {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, (freerunning_cost, ordinal, parts)) in faces.iter_mut().zip(costs) {
        if freerunning_cost.is_none() && (ordinal.is_some() || !parts.is_empty()) {
            return Err(ArtifactError::InvalidReference);
        }
        face.freerunning_cost = freerunning_cost;
        face.freerunning_additional_costs = parts;
        face.freerunning_ordinal = ordinal;
    }
    Ok(())
}
