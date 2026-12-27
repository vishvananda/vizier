//! Zone replacements shared by every producer of a zone-change proposal.

use std::borrow::Cow;

use super::{ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZoneDestination};
use crate::state::{
    EffectKind, LEAVES_BATTLEFIELD_EXILE_CLASS, LEAVES_BATTLEFIELD_EXILE_PREDICATE, MagicState,
    ObjectLocation, ObjectReference, ObjectRole, RegionPlacement, RegionScope, TypedValue,
    ZoneKind, derive_characteristics_shared, duration_active,
};

/// Redirect departures of permanents whose own abilities (printed or granted)
/// carry `StaticRestriction::SourceLeavesBattlefieldExile` to exile (rules
/// 614.1a and 614.6).
pub(super) fn replace_source_leaving_battlefield<'a>(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &'a [ZoneChangeRequest],
) -> Result<Cow<'a, [ZoneChangeRequest]>, ZoneChangeError> {
    let mut replaced = Cow::Borrowed(requests);
    if !context.catalog.programs.replaces_graveyard_moves() {
        return Ok(replaced);
    }
    for (index, request) in requests.iter().enumerate() {
        let Some(object) = state.objects().get(request.object) else {
            continue;
        };
        let Some(instance) = state.instances.get(object.game) else {
            continue;
        };
        let ZoneDestination::Move { location, game, .. } = request.destination else {
            continue;
        };
        if !matches!(object.role, ObjectRole::Permanent(_))
            || instance
                .regions
                .get(object.location.region)
                .is_none_or(|region| region.kind != ZoneKind::Battlefield)
            || (game == object.game
                && instance.regions.get(location.region).is_some_and(|region| {
                    matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Exile)
                }))
        {
            continue;
        }
        let current = derive_characteristics_shared(
            state,
            context.catalog,
            context.characteristic_rules,
            request.object,
        )
        .map_err(ZoneChangeError::Characteristics)?;
        if !crate::game::graveyard_exile_rule::source_leaves_battlefield_exile(
            context.catalog,
            &current,
        ) {
            continue;
        }
        let exile = instance
            .regions
            .iter()
            .find_map(|(id, region)| {
                (region.kind == ZoneKind::Exile && region.scope == RegionScope::Shared)
                    .then_some(id)
            })
            .ok_or(ZoneChangeError::UnknownRegion)?;
        let mut next = ZoneChangeRequest::move_to(
            request.object,
            object.game,
            ObjectLocation {
                region: exile,
                container: None,
            },
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        next.reason = request.reason;
        replaced.to_mut()[index] = next;
    }
    Ok(replaced)
}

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
    if state.effects().is_empty() {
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
