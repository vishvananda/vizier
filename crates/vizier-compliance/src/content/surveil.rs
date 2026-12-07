use super::{ComplianceError, EffectSpec, integer_operand, proto};
use vizier_content_magic::{
    EffectPlayer, MAXIMUM_BOUNDED_ITEMS, RegionKind, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn effect(value: &proto::Value) -> Result<EffectSpec, ComplianceError> {
    let amount = integer_operand(value)?;
    let count = u16::try_from(amount)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        .ok_or_else(|| ComplianceError::invalid("surveil count outside supported bound"))?;
    Ok(EffectSpec::ReorderRegionTop {
        count,
        destination: Some(ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Graveyard,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        }),
    })
}
