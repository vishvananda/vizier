//! Paid unlocks and unlocking effects commit the same Room designation transition.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::room_doors::{
    ROOM_DOORS_DESIGNATION, ROOM_RULE, RoomUnlockTransition, designated,
};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectReference,
    ObjectRole, RoomDoor, RoomUnlock, RulesSource, TargetRef, TypedValue, ZoneKind,
};

pub(super) fn mutations(
    query: RulesQuery<'_>,
    target: &TargetRef,
    selection: RoomUnlock,
    unlock: Option<bool>,
    player: vizier_core::PlayerId,
) -> Vec<MagicEventKind> {
    let TargetRef::Object(id) = target else {
        return Vec::new();
    };
    let Some(object) = query.object(*id) else {
        return Vec::new();
    };
    if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Vec::new();
    }
    if crate::state::room_doors::room_faces(object, query.pack.catalog()).is_none() {
        return Vec::new();
    }
    let before = object.designations.clone();
    let doors = designated(&before);
    let unlock = unlock.unwrap_or_else(|| match selection {
        RoomUnlock::Door(door) => !doors.is_unlocked(door),
        RoomUnlock::Both => true,
    });
    let (change, unlock_player) = if unlock {
        let Some(transition) = RoomUnlockTransition::new(doors, selection, player) else {
            return Vec::new();
        };
        debug_assert!(transition.newly_unlocked().next().is_some());
        (transition.change, Some(transition.player))
    } else {
        let change = match selection {
            RoomUnlock::Door(door) => doors.lock(door),
            RoomUnlock::Both => {
                let left = doors.lock(RoomDoor::Left);
                let right = left.doors.lock(RoomDoor::Right);
                crate::state::RoomDoorChange {
                    doors: right.doors,
                    changed: left.changed || right.changed,
                    fully_unlocked: false,
                }
            }
        };
        (change, None)
    };
    if !change.changed {
        return Vec::new();
    }
    let mut after = before.clone();
    if let Some(value) = after
        .make_vec_mut()
        .iter_mut()
        .find(|value| value.kind == ROOM_DOORS_DESIGNATION)
    {
        value.value = TypedValue::Integer(change.doors.bits().into());
    } else {
        let mut occurrence = DesignationOccurrenceId(query.next_transaction().0);
        while after.iter().any(|value| value.id == occurrence) {
            occurrence.0 = occurrence.0.wrapping_add(1);
        }
        after.push(DesignationState {
            id: occurrence,
            kind: ROOM_DOORS_DESIGNATION,
            slot: 0,
            value: TypedValue::Integer(change.doors.bits().into()),
            source: RulesSource::Rule(ROOM_RULE),
            created_at: query.next_timestamp(),
            duration: Duration::Permanent,
        });
    }
    let mutation = if let Some(player) = unlock_player {
        MagicEventKind::RoomDoorsUnlocked {
            game: query.address().game,
            room: *id,
            player,
            before: before.to_vec(),
            after: after.to_vec(),
        }
    } else {
        MagicEventKind::ObjectDesignationsChanged {
            object: *id,
            before,
            after,
        }
    };
    let mut events = vec![mutation];
    if change.fully_unlocked {
        events.push(MagicEventKind::RoomFullyUnlocked {
            game: query.address().game,
            room: *id,
            player: unlock_player.expect("full unlock requires an unlocking player"),
        });
    }
    events
}

pub(super) fn collect_door_event(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &crate::state::CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    match &event.kind {
        MagicEventKind::RoomDoorsUnlocked {
            room,
            player,
            before,
            after,
            ..
        } => {
            let before = designated(before);
            let after = designated(after);
            let Some(transition) = RoomUnlockTransition::from_doors(before, after, *player) else {
                return Err(EngineFault::ZoneTriggerRegion);
            };
            for door in transition.newly_unlocked() {
                collect_door(
                    state,
                    pack,
                    rules,
                    DoorObservation {
                        cause: event.sequence,
                        room: *room,
                        player: *player,
                        door,
                    },
                    output,
                )?;
            }
        }
        MagicEventKind::ZoneChanged(batch) => {
            for transition in &batch.transitions {
                for successor in &transition.successors {
                    let Some((player, door)) = crate::state::room_entry::cast_door(
                        &transition.last_known.object,
                        &successor.object,
                        pack.catalog(),
                    ) else {
                        continue;
                    };
                    if designated(&successor.object.designations).is_unlocked(door) {
                        collect_door(
                            state,
                            pack,
                            rules,
                            DoorObservation {
                                cause: event.sequence,
                                room: successor.object.id,
                                player,
                                door,
                            },
                            output,
                        )?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn collect(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &crate::state::CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    collect_fully_unlocked(state, pack, rules, event, output)
}

#[derive(Clone, Copy)]
struct DoorObservation {
    cause: vizier_core::EventSeq,
    room: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    door: RoomDoor,
}

fn collect_door(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    observation: DoorObservation,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let DoorObservation {
        cause,
        room,
        player,
        door,
    } = observation;
    let Some(object) = state.objects().get(room) else {
        return Ok(());
    };
    let flow = state
        .active_or_enclosing_flow(object.game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = RulesQuery::for_flow(state, flow.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let Some(faces) = crate::state::room_doors::room_faces(object, pack.catalog()) else {
        return Ok(());
    };
    let face = faces[match door {
        RoomDoor::Left => 0,
        RoomDoor::Right => 1,
    }];
    let current = query
        .current_characteristics(room)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(controller) = current.controller else {
        return Ok(());
    };
    if controller != player {
        return Ok(());
    }
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
    {
        if ability.owner == vizier_content_magic::AbilityOwner::Face(face)
            && ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observes(vizier_content_magic::TriggerEventKind::RoomDoorUnlocked)
                    && trigger.controller_scope
                        == vizier_content_magic::TriggerControllerScope::SourceController
            })
        {
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(room),
                controller,
                caused_by: cause,
                captured: Vec::new(),
            });
        }
    }
    Ok(())
}

fn collect_fully_unlocked(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &crate::state::CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let MagicEventKind::RoomFullyUnlocked { game, player, .. } = event.kind else {
        return Ok(());
    };
    let flow = state
        .active_or_enclosing_flow(game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = RulesQuery::for_flow(state, flow.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
        return Ok(());
    };
    for source in query.objects_in(battlefield) {
        if !query.object(*source).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)) { continue; }
        let current = query
            .current_characteristics(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller != Some(player) {
            continue;
        }
        for ability in query
            .ability_instances(*source, &current.abilities, |ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observes(vizier_content_magic::TriggerEventKind::RoomFullyUnlocked)
                        && trigger.controller_scope
                            == vizier_content_magic::TriggerControllerScope::SourceController
                })
            })
            .map_err(|_| EngineFault::Characteristics)?
        {
            if ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            {
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(*source),
                    controller: player,
                    caused_by: event.sequence,
                    captured: Vec::new(),
                });
            }
        }
    }
    // A card in a graveyard is controlled by its owner (CR 108.4a).
    // Observe only the unlocking player's graveyard: SourceController means
    // that player's own full unlock, even when an opponent owns a Room.
    if let Some(graveyard) = query.optional_location(ZoneKind::Graveyard, Some(player)) {
        for &source in query.objects_in(graveyard) {
            let Some(object) = query.object(source) else {
                continue;
            };
            if !matches!(object.role, ObjectRole::ZoneCard) || query.owner(source) != Some(player) {
                continue;
            }
            let Some(definition) = super::trigger_reference::card_definition(object) else {
                continue;
            };
            let Some(face) = pack.default_face(definition) else {
                continue;
            };
            for ability in face
                .abilities
                .iter()
                .filter_map(|id| pack.catalog().ability(*id))
            {
                if ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Graveyard)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(vizier_content_magic::TriggerEventKind::RoomFullyUnlocked)
                            && trigger.controller_scope
                                == vizier_content_magic::TriggerControllerScope::SourceController
                    })
                {
                    output.push(ObservedTrigger {
                        address: query.address(),
                        ability: ability.clone(),
                        source: ObjectReference::Live(source),
                        controller: player,
                        caused_by: event.sequence,
                        captured: Vec::new(),
                    });
                }
            }
        }
    }
    Ok(())
}

pub(super) fn unlock_selection(
    catalog: &vizier_content_magic::DefinitionCatalog,
    definition: vizier_content_magic::AbilityDefId,
) -> Option<RoomUnlock> {
    vizier_content_magic::room_unlock_selection(catalog, definition)
}

pub(super) fn unlock_available(
    engine: &crate::MagicEngine,
    source: vizier_core::ObjectId,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    let Some(selection) = unlock_selection(engine.pack.catalog(), ability.id) else {
        return true;
    };
    let Some(object) = engine.state.active_object(source) else {
        return false;
    };
    crate::state::room_doors::room_faces(object, engine.pack.catalog()).is_some()
        && match selection {
            RoomUnlock::Door(door) => !designated(&object.designations).is_unlocked(door),
            RoomUnlock::Both => false,
        }
}

#[cfg(test)]
#[path = "room_event_time_tests.rs"]
mod event_time_tests;
