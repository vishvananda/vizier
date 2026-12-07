use vizier_content_magic::RegionKind;
use vizier_content_magic::{EffectPlayer, EffectSpec, ZoneMoveDestination, ZoneMovePlacement};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::{ComplianceError, content_support::integer_operand};

pub(super) fn effect(count: &proto::Value) -> Result<EffectSpec, ComplianceError> {
    let count = integer_operand(count)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|count| *count > 0)
        .ok_or_else(|| ComplianceError::invalid("scry count must fit the bounded action"))?;
    Ok(EffectSpec::ReorderRegionTop {
        count,
        destination: Some(ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Library,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Bottom,
        }),
    })
}
