//! Typed stored mana replacements, shared by current and frozen characteristics.
use vizier_content_magic::{BasicLandType, ManaColor};

use super::super::super::{decode_basic_land_type, encode_basic_land_type};
use super::{WireError, decode_mana_kind, encode_mana_kind, wire};
use crate::state::ManaKind;

pub(super) fn encode_mana_replacement(
    (land_type, color): (BasicLandType, ManaColor),
) -> wire::ManaTypeReplacement {
    let kind = match color {
        ManaColor::White => ManaKind::White,
        ManaColor::Blue => ManaKind::Blue,
        ManaColor::Black => ManaKind::Black,
        ManaColor::Red => ManaKind::Red,
        ManaColor::Green => ManaKind::Green,
        ManaColor::Colorless => ManaKind::Colorless,
    };
    wire::ManaTypeReplacement {
        land_type: encode_basic_land_type(land_type),
        mana_kind: encode_mana_kind(kind),
    }
}

pub(super) fn decode_mana_replacement(
    value: wire::ManaTypeReplacement,
) -> Result<(BasicLandType, ManaColor), WireError> {
    let kind = decode_mana_kind(value.mana_kind)?;
    let color = match kind {
        ManaKind::White => ManaColor::White,
        ManaKind::Blue => ManaColor::Blue,
        ManaKind::Black => ManaColor::Black,
        ManaKind::Red => ManaColor::Red,
        ManaKind::Green => ManaColor::Green,
        ManaKind::Colorless => ManaColor::Colorless,
    };
    Ok((
        decode_basic_land_type(
            value.land_type,
            "characteristics.mana_replacements.land_type",
        )?,
        color,
    ))
}
