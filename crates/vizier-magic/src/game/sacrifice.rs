//! Shared sacrifice request construction for typed rule actions.

use super::query::RulesQuery;

use super::EngineFault;
use crate::state::{
    ObjectRole, RegionPlacement, TargetRef, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

pub(super) fn request<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(target) = target else {
        return Ok(None);
    };
    let Some(object) = engine.object(*target) else {
        return Ok(None);
    };
    if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        || !super::forbidden_change::can_sacrifice(engine, *target)
    {
        return Ok(None);
    }
    let owner = engine.owner(*target).ok_or(EngineFault::SpellOwner)?;
    Ok(Some(
        ZoneChangeRequest::move_to(
            *target,
            engine.address().game,
            engine.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_reason(ZoneMoveReason::Sacrifice),
    ))
}
