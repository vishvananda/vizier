//! Aura-specific validation and attachment facts for the common entry planner.

use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, RelationKind,
    RelationState, RulesSource, TargetRef,
};

pub(super) fn attachment_target(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<TargetRef>, EngineFault> {
    let ObjectRole::Spell(spell) = &engine
        .state
        .objects()
        .get(object)
        .ok_or(EngineFault::SpellDefinition)?
        .role
    else {
        return Err(EngineFault::SpellDefinition);
    };
    if super::face_down_cast::is_face_down(engine, object) {
        return Ok(None);
    }
    let Some(ability) = engine.rules_query().aura_spell_ability(object) else {
        return Ok(None);
    };
    let Some(target @ (TargetRef::Object(_) | TargetRef::Player(_))) =
        spell.choices.targets().next()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    if !super::query::target_matches(
        engine,
        &ability.targets[0].predicate,
        spell.controller,
        &ObjectReference::Live(object),
        Some(&spell.choices.variables),
        target,
    ) {
        if super::bestow::bestowed(&engine.state, object) {
            return Ok(None);
        }
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Some(target.clone()))
}

pub(super) fn player_attachment_event(
    engine: &MagicEngine,
    aura: ObjectId,
    player: vizier_core::PlayerId,
) -> Result<MagicEventKind, EngineFault> {
    let id = engine
        .state
        .relations()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    Ok(MagicEventKind::RelationCreated(RelationState {
        id,
        game: engine.state.active_game_id(),
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(aura),
        to: RelationEndpoint::Player(player),
        source: RulesSource::Object(ObjectReference::Live(aura)),
        created_at: engine.state.next_timestamp,
        duration: Duration::WhileSource(ObjectReference::Live(aura)),
    }))
}

pub(super) fn attachment_event(
    engine: &MagicEngine,
    aura: ObjectId,
    target: ObjectId,
) -> Result<MagicEventKind, EngineFault> {
    attachment_events(engine, &[(aura, target)])?
        .pop()
        .ok_or(EngineFault::Arena)
}

pub(super) fn attachment_events(
    engine: &MagicEngine,
    attachments: &[(ObjectId, ObjectId)],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let ids = engine
        .state
        .relations()
        .next_ids_with_limit(attachments.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    Ok(ids
        .into_iter()
        .zip(attachments)
        .map(|(id, &(aura, target))| {
            MagicEventKind::RelationCreated(RelationState {
                id,
                game: engine.state.active_game_id(),
                kind: RelationKind::Attachment,
                from: RelationEndpoint::Object(aura),
                to: RelationEndpoint::Object(target),
                source: RulesSource::Object(ObjectReference::Live(aura)),
                created_at: engine.state.next_timestamp,
                duration: Duration::WhileSource(ObjectReference::Live(aura)),
            })
        })
        .collect())
}
