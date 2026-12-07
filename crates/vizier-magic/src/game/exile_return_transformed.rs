//! Exile and return uses the successor of the committed exile, never a stale ID.
use super::command::{ConditionalZoneMoveFollowup, ConditionalZoneMovePlan};
use super::{EngineFault, query::RulesQuery};
use crate::state::{CardSubstrate, ObjectRole, TargetRef, ZoneChangeRequest, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    controller: PlayerId,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let TargetRef::Object(source) = target else {
        return Ok(None);
    };
    if !query.object(*source).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(None);
    }
    let Some(request) = super::zone_move::plan(
        query,
        target,
        query.location(ZoneKind::Exile, None),
        controller,
    )?
    else {
        return Ok(None);
    };
    Ok(Some(ConditionalZoneMovePlan::Single {
        request,
        then: vec![ConditionalZoneMoveFollowup::ReturnTransformed { controller }],
    }))
}

pub(super) fn return_request(
    query: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some(state) = query.object(object) else {
        return Ok(None);
    };
    if state.location != query.location(ZoneKind::Exile, None) {
        return Ok(None);
    }
    let Some(card) = state.representation.card_like() else {
        return Ok(None);
    };
    if !matches!(card.substrate, CardSubstrate::Components { .. }) {
        return Ok(None);
    }
    let Some(definition) = card
        .card_definition()
        .and_then(|id| query.pack.catalog().card(id))
    else {
        return Ok(None);
    };
    if definition.layout != vizier_content_magic::Layout::Transform {
        return Ok(None);
    }
    let [_, back] = definition.faces.as_slice() else {
        return Ok(None);
    };
    super::zone_move::plan_with_face(
        query,
        &TargetRef::Object(object),
        query.location(ZoneKind::Battlefield, None),
        controller,
        *back,
    )
}
