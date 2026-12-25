//! The public lit numbers of Attraction cards.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind, nonzero, proto};
use vizier_magic::{AnalysisHandle, SemanticAttractionLights};

pub(super) fn encode(rows: &[SemanticAttractionLights]) -> Vec<proto::AttractionLights> {
    rows.iter()
        .map(|row| proto::AttractionLights {
            object: row.object.0,
            component_index: row.component_index,
            lights: u32::from(row.lights),
        })
        .collect()
}

pub(super) fn decode(
    rows: Vec<proto::AttractionLights>,
) -> Result<Vec<SemanticAttractionLights>, WireError> {
    let invalid = || WireError::new(WireErrorKind::InvalidDomain, "graph.attraction_lights");
    let rows = rows
        .into_iter()
        .map(|row| {
            Ok(SemanticAttractionLights {
                object: AnalysisHandle(nonzero(row.object, "graph.attraction_lights.object")?),
                component_index: row.component_index,
                // Only the numbers one to six can be lit.
                lights: u8::try_from(row.lights)
                    .ok()
                    .filter(|lights| *lights != 0 && lights & !0b111_1110 == 0)
                    .ok_or_else(invalid)?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    if rows.windows(2).any(|pair| {
        (pair[0].object, pair[0].component_index) >= (pair[1].object, pair[1].component_index)
    }) {
        return Err(invalid());
    }
    Ok(rows)
}
