//! Optional catalog encoding for splice; packs without it retain their encoding.

use super::{
    ArtifactError, Decoder, DefinitionCatalog, Encoder, FaceDefinition, decode_id, decode_ids,
    encode_id, encode_ids,
};
use crate::{SpliceDefinition, SpliceQualification};

const MARKER: u32 = 0xCA7A_01A8;

pub(super) fn encode_marker(encoder: &mut Encoder, catalog: &DefinitionCatalog) -> bool {
    let enabled = catalog.faces.iter().any(|face| !face.splice.is_empty());
    if enabled {
        encoder.u32(MARKER);
    }
    enabled
}

pub(super) fn payload(bytes: &[u8]) -> (bool, &[u8]) {
    if bytes.get(..4) == Some(&MARKER.to_le_bytes()) {
        (true, &bytes[4..])
    } else {
        (false, bytes)
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    splice: &SpliceDefinition,
) -> Result<(), ArtifactError> {
    let nonmana = !splice.additional_costs.is_empty();
    match &splice.qualification {
        SpliceQualification::CardTypes(types) => {
            encoder.u8(if nonmana { 2 } else { 0 });
            encode_ids(encoder, types)?;
        }
        SpliceQualification::Subtype(subtype) => {
            encoder.u8(if nonmana { 3 } else { 1 });
            encode_id(encoder, *subtype);
        }
    }
    encode_id(encoder, splice.cost);
    if nonmana {
        super::encode_vec(
            encoder,
            &splice.additional_costs,
            super::additional_cost::encode,
        )?;
    }
    Ok(())
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<SpliceDefinition, ArtifactError> {
    let tag = decoder.u8()?;
    let qualification = match tag {
        0 | 2 => SpliceQualification::CardTypes(decode_ids(decoder)?),
        1 | 3 => SpliceQualification::Subtype(decode_id(decoder)?),
        _ => return Err(ArtifactError::InvalidReference),
    };
    Ok(SpliceDefinition {
        qualification,
        cost: decode_id(decoder)?,
        additional_costs: if tag >= 2 {
            decoder.vec(super::additional_cost::decode)?
        } else {
            Vec::new()
        },
    })
}

pub(super) fn validate(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
) -> Result<(), ArtifactError> {
    for splice in &face.splice {
        let cost = catalog
            .cost(splice.cost)
            .ok_or(ArtifactError::InvalidReference)?;
        if cost.symbols.is_empty() && splice.additional_costs.is_empty() {
            return Err(ArtifactError::InvalidReference);
        }
        super::validate_additional_costs(catalog, &splice.additional_costs)?;
        match &splice.qualification {
            SpliceQualification::CardTypes(types) => {
                if types.is_empty()
                    || types.iter().enumerate().any(|(index, kind)| {
                        types[..index].contains(kind)
                            || catalog.registries.card_types.get(*kind).is_none()
                    })
                {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            SpliceQualification::Subtype(subtype) => {
                if catalog.registries.subtypes.get(*subtype).is_none() {
                    return Err(ArtifactError::InvalidReference);
                }
            }
        }
    }
    Ok(())
}
