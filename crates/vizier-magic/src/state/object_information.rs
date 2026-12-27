//! Frozen information for an object that still has an identity but is unavailable.

use std::sync::Arc;

use vizier_core::{EventSeq, ObjectId};

use super::{EventApplyError, LastKnownState, MagicState, ObjectReference, ObjectRole, TypedValue};

pub(crate) use super::LAST_AVAILABLE_INFORMATION_DESIGNATION as LAST_AVAILABLE_INFORMATION;

/// Information queries use a snapshot during temporary absence. Mutations still
/// require a live, available target. Phasing in restores current information.
pub(crate) fn for_reference(
    state: &MagicState,
    reference: &ObjectReference,
) -> Option<ObjectReference> {
    let id = match reference {
        ObjectReference::Live(id) => id,
        ObjectReference::LastKnown(id) => {
            return state.last_known.get(*id).map(|_| reference.clone());
        }
    };
    let object = state.objects().get(*id)?;
    if !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out) {
        return Some(reference.clone());
    }
    let designation = object
        .designations
        .iter()
        .find(|value| value.kind == LAST_AVAILABLE_INFORMATION)?;
    let TypedValue::Object(ObjectReference::LastKnown(snapshot)) = designation.value else {
        return None;
    };
    (state.last_known.get(snapshot)?.object.id == *id)
        .then_some(ObjectReference::LastKnown(snapshot))
}

pub(super) fn validate_phase_change(
    state: &MagicState,
    object: ObjectId,
    before: &super::PermanentState,
    after: &super::PermanentState,
) -> Result<(), EventApplyError> {
    if before.phased_out == after.phased_out {
        return Ok(());
    }
    let current = state
        .objects()
        .get(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let mut links = current
        .designations
        .iter()
        .filter(|value| value.kind == LAST_AVAILABLE_INFORMATION);
    let link = links.next();
    if !after.phased_out {
        return if link.is_none() {
            Ok(())
        } else {
            Err(EventApplyError::Precondition)
        };
    }
    let Some(super::DesignationState {
        value: TypedValue::Object(ObjectReference::LastKnown(id)),
        ..
    }) = link
    else {
        return Err(EventApplyError::Precondition);
    };
    let snapshot = state
        .last_known
        .get(*id)
        .ok_or(EventApplyError::Precondition)?;
    if links.next().is_some()
        || snapshot.object.id != object
        || snapshot.game != current.game
        || snapshot.object.role != ObjectRole::Permanent(before.clone())
    {
        return Err(EventApplyError::Precondition);
    }
    Ok(())
}

pub(crate) fn incarnation(state: &MagicState, reference: &ObjectReference) -> Option<ObjectId> {
    match reference {
        ObjectReference::Live(id) => Some(*id),
        ObjectReference::LastKnown(id) => Some(state.last_known.get(*id)?.object.id),
    }
}

pub(super) fn validate_live_link(
    state: &MagicState,
    object: &super::ObjectState,
) -> Result<(), super::StateValidationError> {
    let phased = matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out);
    let mut links = object
        .designations
        .iter()
        .filter(|value| value.kind == LAST_AVAILABLE_INFORMATION);
    let Some(link) = links.next() else {
        // An initial fixture may start absent without pre-game information.
        // Actual phase-out events require capture; information lookup refuses
        // an absent source without a link rather than inventing its history.
        return Ok(());
    };
    let TypedValue::Object(ObjectReference::LastKnown(id)) = &link.value else {
        return Err(super::StateValidationError::InvalidLastKnown);
    };
    let snapshot = state
        .last_known
        .get(*id)
        .ok_or(super::StateValidationError::InvalidLastKnown)?;
    if !phased
        || links.next().is_some()
        || link.slot != 0
        || link.duration != super::Duration::Permanent
        || snapshot.object.id != object.id
        || snapshot.game != object.game
        || !matches!(&snapshot.object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    {
        return Err(super::StateValidationError::InvalidLastKnown);
    }
    Ok(())
}

pub(super) fn apply(
    state: &mut MagicState,
    snapshot: &LastKnownState,
    event: EventSeq,
) -> Result<(), EventApplyError> {
    let object = state
        .objects()
        .get(snapshot.object.id)
        .ok_or(EventApplyError::UnknownObject)?;
    if snapshot.id.index() as usize != state.last_known.len()
        || snapshot.game != object.game
        || snapshot.object != *object
        || snapshot.observed_at > event
        || snapshot.effective_owner
            != super::transition::effective_owner(state, object).map_err(EventApplyError::Zone)?
        || snapshot.visibility
            != super::capture_visibility_scope(state, object, snapshot.effective_owner)
                .map_err(EventApplyError::Zone)?
        || !(matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || (matches!(&object.role, ObjectRole::ZoneCard)
                && state
                    .instances
                    .get(object.game)
                    .and_then(|game| game.regions.get(object.location.region))
                    .is_some_and(|region| region.kind == super::ZoneKind::Hand)))
        // Who goaded the object needs the catalog, so it is not derived again.
        || snapshot
            .relations
            .iter()
            .filter(|relation| relation.kind != super::RelationKind::Goaded)
            .ne(super::transition::last_known_relations(state, object.id).iter())
    {
        return Err(EventApplyError::Precondition);
    }
    let mut stored = snapshot.clone();
    super::object_information_designations::freeze_self_lifetimes(&mut stored);
    Arc::make_mut(&mut state.last_known)
        .insert(stored)
        .map_err(|_| EventApplyError::Arena)?;
    Ok(())
}
