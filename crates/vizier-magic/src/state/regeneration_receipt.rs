//! The additional operands a regeneration shield retains for its linked rider.

use vizier_content_magic::AbilityDefId;
use vizier_core::CheckedI64;
use vizier_rules::ProposalKind;

use super::{
    EffectId, EffectKind, EffectState, EventApplyError, MagicState, ObjectReference, ObjectRole,
    REGENERATION_DESTROY_PREDICATE, REGENERATION_REPLACEMENT_CLASS, TypedValue,
};

pub(crate) fn rider<'a, Object, Timestamp, Effect, Event, Reference, Component>(
    kind: &EffectKind<Object, Timestamp, Effect, Event>,
    captures: &'a [TypedValue<Reference, Component>],
) -> Option<(&'a Reference, AbilityDefId)> {
    if !matches!(kind, EffectKind::Replacement(replacement)
        if replacement.proposal_kind == ProposalKind::ZoneMove
            && replacement.predicate == Some(REGENERATION_DESTROY_PREDICATE)
            && replacement.priority == REGENERATION_REPLACEMENT_CLASS
            && replacement.remaining == Some(CheckedI64::new(1)))
    {
        return None;
    }
    match captures {
        [
            TypedValue::Object(target),
            TypedValue::AbilityDefinition(ability),
        ] => Some((target, *ability)),
        _ => None,
    }
}

pub(super) fn apply(
    state: &mut MagicState,
    effect: EffectId,
    before: &EffectState,
) -> Result<(), EventApplyError> {
    let Some((ObjectReference::Live(target), _)) = rider(&before.kind, &before.captured) else {
        return Err(EventApplyError::Precondition);
    };
    if before.controller.is_none()
        || !super::duration_active(state, &before.duration)
        || !state.objects().get(*target).is_some_and(|object| {
            object.game == before.game
                && matches!(&object.role, ObjectRole::Permanent(value) if !value.phased_out)
        })
    {
        return Err(EventApplyError::Precondition);
    }
    super::event::remove_effect(state, effect, before)
}
