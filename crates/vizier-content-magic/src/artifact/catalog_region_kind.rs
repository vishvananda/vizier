//! Decode stable zone-region tags for catalog operations.
use super::{ArtifactError, RegionKind, unknown};

pub(super) fn decode_region_kind(tag: u8) -> Result<RegionKind, ArtifactError> {
    Ok(match tag {
        1 => RegionKind::Library,
        2 => RegionKind::Hand,
        3 => RegionKind::Graveyard,
        4 => RegionKind::Battlefield,
        5 => RegionKind::Stack,
        6 => RegionKind::Exile,
        7 => RegionKind::Command,
        8 => RegionKind::Ante,
        _ => return Err(unknown("region_kind", tag)),
    })
}
