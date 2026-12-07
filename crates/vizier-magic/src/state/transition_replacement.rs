//! Zone replacements shared by every producer of a zone-change proposal.

use std::borrow::Cow;

use super::{ZoneChangeError, ZoneChangeRequest, ZoneDestination};
use crate::state::{
    EffectKind, LEAVES_BATTLEFIELD_EXILE_CLASS, LEAVES_BATTLEFIELD_EXILE_PREDICATE, MagicState,
    ObjectLocation, ObjectReference, ObjectRole, RegionPlacement, RegionScope, TypedValue,
    ZoneKind, duration_active,
};

pub(super) fn replace_leaving_battlefield<'a>(
    state: &MagicState,
    request: &'a ZoneChangeRequest,
) -> Result<Cow<'a, ZoneChangeRequest>, ZoneChangeError> {
    let object = state
        .objects()
        .get(request.object)
        .ok_or(ZoneChangeError::UnknownObject)?;
    let instance = state
        .instances
        .get(object.game)
        .ok_or(ZoneChangeError::UnknownRegion)?;
    let ZoneDestination::Move { location, game, .. } = request.destination else {
        return Ok(Cow::Borrowed(request));
    };
    if !matches!(object.role, ObjectRole::Permanent(_))
        || instance
            .regions
            .get(object.location.region)
            .is_none_or(|region| region.kind != ZoneKind::Battlefield)
        || (game == object.game
            && instance
                .regions
                .get(location.region)
                .is_some_and(|region| region.kind == ZoneKind::Battlefield))
    {
        return Ok(Cow::Borrowed(request));
    }
    let marked = state.active_effects().any(|(_, effect)| {
        effect.game == object.game
            && duration_active(state, &effect.duration)
            && matches!(&effect.kind, EffectKind::Replacement(replacement)
                if replacement.proposal_kind == vizier_rules::ProposalKind::ZoneMove
                    && replacement.predicate == Some(LEAVES_BATTLEFIELD_EXILE_PREDICATE)
                    && replacement.priority == LEAVES_BATTLEFIELD_EXILE_CLASS)
            && effect.captured.as_slice()
                == [TypedValue::Object(ObjectReference::Live(request.object))]
    });
    if !marked {
        return Ok(Cow::Borrowed(request));
    }
    let exile = instance
        .regions
        .iter()
        .find_map(|(id, region)| {
            (region.kind == ZoneKind::Exile && region.scope == RegionScope::Shared).then_some(id)
        })
        .ok_or(ZoneChangeError::UnknownRegion)?;
    let mut replaced = ZoneChangeRequest::move_to(
        request.object,
        object.game,
        ObjectLocation {
            region: exile,
            container: None,
        },
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    replaced.reason = request.reason;
    Ok(Cow::Owned(replaced))
}
