//! CR 614.12 and 730: initialize the designation during entry, and observe changes.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::{
    CardPack,
    state::{
        CharacteristicRules, CommittedEvent, DayNight, MagicEventKind, MagicState, ObjectReference,
        ObjectRole, ObjectState, ZoneKind,
    },
};
use vizier_content_magic::{AbilityZone, StaticOperation, TriggerEventKind};

/// Inject the intrinsic designation before the transfer that establishes it.
pub(super) fn next_boundary_event(
    state: &MagicState,
    pack: &CardPack,
    remaining: &mut std::collections::VecDeque<MagicEventKind>,
) -> Option<MagicEventKind> {
    let kind = remaining.pop_front()?;
    if let Some(day) = before_entry(state, pack, &kind) {
        remaining.push_front(kind);
        Some(day)
    } else {
        Some(kind)
    }
}

/// This entry replacement precedes the zone event, so existing observers see the
/// designation during entry. Presence, phasing in, and turning face up do not apply it.
pub(super) fn before_entry(
    state: &MagicState,
    pack: &CardPack,
    event: &MagicEventKind,
) -> Option<MagicEventKind> {
    let (game, applies) = match event {
        MagicEventKind::ZoneChanged(batch) => (
            batch.game,
            batch.transitions.iter().any(|transition| {
                transition
                    .successors
                    .iter()
                    .any(|successor| initializes(state, pack, &successor.object))
            }),
        ),
        MagicEventKind::ObjectCreated { object, .. } => {
            (object.game, initializes(state, pack, object))
        }
        _ => return None,
    };
    (applies && state.instances.get(game)?.day_night == DayNight::Neither).then_some(
        MagicEventKind::DayNightChanged {
            game,
            before: DayNight::Neither,
            after: DayNight::Day,
        },
    )
}

fn initializes(state: &MagicState, pack: &CardPack, object: &ObjectState) -> bool {
    if state
        .instances
        .get(object.game)
        .and_then(|game| game.regions.get(object.location.region))
        .is_none_or(|region| region.kind != ZoneKind::Battlefield)
        || !matches!(object.role, ObjectRole::Permanent(_))
    {
        return false;
    }
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    if card.face.face_down.is_some() {
        return false;
    }
    let abilities = if let Some(copy) = &card.copy {
        copy.copiable.abilities.as_slice()
    } else {
        let Some(face) = pack.catalog().face(card.face.face) else {
            return false;
        };
        face.abilities.as_slice()
    };
    abilities
        .iter()
        .copied()
        .filter_map(|id| pack.catalog().ability(id))
        .filter_map(|ability| ability.programs.replacement)
        .filter_map(|id| pack.catalog().program(id))
        .any(|program| {
            vizier_content_magic::decode_static_operation(program)
                == Ok(StaticOperation::InitializeDayAsEnters)
        })
}

pub(super) fn collect(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let MagicEventKind::DayNightChanged {
        game,
        before,
        after,
    } = event.kind
    else {
        return Ok(());
    };
    if !matches!(
        (before, after),
        (DayNight::Day, DayNight::Night) | (DayNight::Night, DayNight::Day)
    ) {
        return Ok(());
    }
    let flow = state
        .active_or_enclosing_flow(game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = RulesQuery::for_flow(state, flow.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
        return Ok(());
    };
    for source in query.objects_in(battlefield) {
        if !query
            .object(*source)
            .is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(p) if !p.phased_out))
        {
            continue;
        }
        let current = query
            .current_characteristics(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(controller) = current.controller else {
            continue;
        };
        for ability in query
            .ability_instances(*source, &current.abilities, |ability| {
                ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::DayNightChanged))
            })
            .map_err(|_| EngineFault::Characteristics)?
        {
            if ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
            {
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(*source),
                    controller,
                    caused_by: event.sequence,
                    captured: Vec::new(),
                });
            }
        }
    }
    for watcher in super::graveyard_watchers::watching(query, TriggerEventKind::DayNightChanged)? {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: watcher.ability.clone(),
            source: watcher.source,
            controller: watcher.controller,
            caused_by: event.sequence,
            captured: Vec::new(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "day_night_abilities_tests.rs"]
pub(super) mod tests;
