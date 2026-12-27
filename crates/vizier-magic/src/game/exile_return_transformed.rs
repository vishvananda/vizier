//! Transformed returns. Exile and return uses the successor of the committed
//! exile, never a stale ID. A graveyard return moves only the named card.
use super::command::{ConditionalZoneMoveFollowup, ConditionalZoneMovePlan};
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    CardSubstrate, ObjectLocation, ObjectRole, TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    controller: PlayerId,
    under_owner: bool,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let TargetRef::Object(source) = target else {
        return Ok(None);
    };
    if !query.object(*source).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(None);
    }
    let returning_controller = if under_owner {
        let Some(owner) = query.owner(*source) else {
            return Ok(None);
        };
        owner
    } else {
        controller
    };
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
        then: vec![ConditionalZoneMoveFollowup::ReturnTransformed {
            controller: returning_controller,
        }],
    }))
}

/// The card moves only while it is still in its owner's graveyard (400.7).
pub(super) fn plan_from_graveyard(
    query: RulesQuery<'_>,
    target: &TargetRef,
    controller: PlayerId,
    tapped: bool,
    host: Option<&TargetRef>,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let TargetRef::Object(card) = target else {
        return Ok(None);
    };
    let Some(owner) = query.owner(*card) else {
        return Ok(None);
    };
    // A card that a replacement sent to exile instead is found there, as
    // the object that the event made (rule 400.7).
    let exile = query.location(ZoneKind::Exile, None);
    let origin = if query
        .object(*card)
        .is_some_and(|state| state.location == exile)
    {
        exile
    } else {
        query.location(ZoneKind::Graveyard, Some(owner))
    };
    let Some(mut request) = transformed_entry_request(query, *card, origin, controller, tapped)?
    else {
        return Ok(None);
    };
    if let Some(host) = host {
        // An Aura that cannot enchant its host stays where it is (303.4i).
        let Some(attached) =
            super::aura_entry::entering_attached(query, vec![request], Some(host))?.pop()
        else {
            return Ok(None);
        };
        request = attached;
    }
    Ok(Some(ConditionalZoneMovePlan::Single {
        request,
        then: Vec::new(),
    }))
}

pub(super) fn return_request(
    query: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let exile = query.location(ZoneKind::Exile, None);
    transformed_entry_request(query, object, exile, controller, false)
}

/// A card without a permanent back face stays where it is (712.14a and
/// 712.14b). Tokens and copies have no back face to show.
fn transformed_entry_request(
    query: RulesQuery<'_>,
    object: ObjectId,
    origin: ObjectLocation,
    controller: PlayerId,
    tapped: bool,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some(state) = query.object(object) else {
        return Ok(None);
    };
    if state.location != origin {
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
    if !query.pack.is_permanent_face(*back) {
        return Ok(None);
    }
    super::zone_move::plan_with_face(
        query,
        &TargetRef::Object(object),
        query.location(ZoneKind::Battlefield, None),
        controller,
        *back,
        tapped,
    )
}
