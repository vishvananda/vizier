//! Attached token batches reserve relation identities as well as object identities.
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference, TargetRef};
use vizier_content_magic::TokenDefId;
use vizier_core::PlayerId;

pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    definition: TokenDefId,
    controller: PlayerId,
    target: &TargetRef,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let TargetRef::Object(target) = target else {
        return Ok(Vec::new());
    };
    let mut events =
        super::token_creation::plan_after(engine, source, controller, definition, 1, pending)?;
    let [MagicEventKind::ObjectCreated { object, .. }] = events.as_slice() else {
        return Err(EngineFault::Arena);
    };
    let id = object.id;
    if !super::token_role::can_attach_created(engine, definition, id, *target)? {
        return Ok(Vec::new());
    }
    let reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::RelationCreated(_)))
        .count();
    let relation_id = engine
        .state
        .relations()
        .next_ids_with_limit(
            reserved.checked_add(1).ok_or(EngineFault::Arena)?,
            super::MAXIMUM_LIVE_ARENA_ENTRIES,
        )
        .map_err(|_| EngineFault::Arena)?
        .pop()
        .ok_or(EngineFault::Arena)?;
    let mut attachment = super::aura_resolution::attachment_event(engine, id, *target)?;
    let MagicEventKind::RelationCreated(relation) = &mut attachment else {
        return Err(EngineFault::Arena);
    };
    relation.id = relation_id;
    events.push(attachment);
    Ok(events)
}
