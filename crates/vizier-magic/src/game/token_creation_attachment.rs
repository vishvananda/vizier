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
    // Each token of the attached definition that the creation gives attaches.
    let mut tokens = Vec::new();
    for event in &events {
        let MagicEventKind::ObjectCreated { object, .. } = event else {
            return Err(EngineFault::Arena);
        };
        if super::token_creation::of_definition(object, definition) {
            tokens.push(object.id);
        }
    }
    let mut reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::RelationCreated(_)))
        .count();
    // A replacement may have supplied ordinary permanents instead of
    // attachment tokens. Those permanents need no attachment to enter.
    if tokens.is_empty() {
        return Ok(events);
    }
    let created = events.len();
    for id in tokens {
        if !super::token_role::can_attach_created(engine, definition, id, *target, controller)? {
            continue;
        }
        reserved = reserved.checked_add(1).ok_or(EngineFault::Arena)?;
        let relation_id = engine
            .state
            .relations()
            .next_ids_with_limit(reserved, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)?
            .pop()
            .ok_or(EngineFault::Arena)?;
        let mut attachment = super::aura_resolution::attachment_event(engine, id, *target)?;
        let MagicEventKind::RelationCreated(relation) = &mut attachment else {
            return Err(EngineFault::Arena);
        };
        relation.id = relation_id;
        events.push(attachment);
    }
    // A token that cannot attach is not created (rule 303.4i).
    if events.len() == created {
        return Ok(Vec::new());
    }
    Ok(events)
}
