//! Dungeon rooms queue their ordinary typed abilities and expose public sources.
use crate::game::{EngineFault, query_environment::RulesEnvironment};
use crate::state::{CommittedEvent, MagicEventKind, MagicState, ObjectReference};
use vizier_content_magic::{AbilityKind, AbilityZone, TriggerControllerScope, TriggerEventKind};
pub(in crate::game) fn room_trigger_events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = queries.query(state);
    let MagicEventKind::DungeonProgressChanged {
        game,
        player,
        before,
        after,
    } = &event.kind
    else {
        return Ok(Vec::new());
    };
    if *game != query.address().game || before.visit == after.visit {
        return Ok(Vec::new());
    }
    let Some(visit) = after.visit else {
        return Ok(Vec::new());
    };
    let definition = query
        .pack
        .catalog()
        .dungeons
        .get(&visit.definition())
        .ok_or(EngineFault::AbilityDefinition)?;
    let room = definition
        .room(visit.room())
        .ok_or(EngineFault::AbilityDefinition)?;
    let ability = query
        .pack
        .catalog()
        .ability(room.ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if ability.kind != AbilityKind::Triggered
        || visit.owner() != *player
        || ability.active_zones.zones != [AbilityZone::Command]
        || trigger.event != TriggerEventKind::DungeonRoomEntered(room.id)
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(EngineFault::AbilityDefinition);
    }
    // Queue at the entry event, before an SBA scan. A waiting room trigger
    // therefore already prevents bottom-room completion, even before APNAP placement.
    // A rules-created dungeon is public, including its chosen face. Creation
    // alone does not grant recipient knowledge of a virtual card.
    let mut events = if before
        .visit
        .is_none_or(|old| old.source() != visit.source())
    {
        crate::game::knowledge::objects_mutations(
            query,
            &crate::state::RulesSource::Object(ObjectReference::Live(visit.source())),
            &query.players_in_apnap_order(),
            &[visit.source()],
        )?
    } else {
        Vec::new()
    };
    let mut observed = vec![crate::game::triggers::ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: ObjectReference::Live(visit.source()),
        controller: *player,
        caused_by: event.sequence,
        captured: Vec::new(),
    }];
    // A rule can add a time to a room ability (rule 603.2d).
    crate::game::trigger_rule::apply_uncaused(query, &mut observed, 0)?;
    events.extend(crate::game::triggers::enqueue_triggers(state, observed)?);
    Ok(events)
}
