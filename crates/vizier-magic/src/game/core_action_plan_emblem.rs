//! Create a command-zone marker for a verified emblem definition.

use std::collections::BTreeMap;

use vizier_content_magic::AbilityDefId;
use vizier_core::PlayerId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    MagicEventKind, ObjectProvenance, ObjectRole, ObjectState, PlayerParticipation,
    RegionPlacement, Representation, ZoneKind, emblem,
};

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    ability: AbilityDefId,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if !query
        .active_game()
        .players
        .get(&player)
        .is_some_and(|state| state.participation == PlayerParticipation::Playing)
    {
        return Err(EngineFault::TriggerPlayer);
    }
    let catalog = engine.pack.catalog();
    let definition = catalog
        .ability(ability)
        .and_then(|ability| ability.emblem_definition)
        .filter(|id| emblem::ability_face(catalog, *id).is_some())
        .ok_or(EngineFault::AbilityDefinition)?;
    let location = query
        .optional_location(ZoneKind::Command, None)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::ObjectCreated { .. }))
        .count();
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(reserved + 1, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .pop()
        .ok_or(EngineFault::Arena)?;
    let timestamp = query.next_timestamp();
    pending.push(MagicEventKind::ObjectCreated {
        object: Box::new(ObjectState {
            id,
            game: query.address().game,
            location,
            representation: Representation::Emblem {
                definition,
                owner: player,
                source: None,
            },
            role: ObjectRole::Emblem { controller: player },
            keyword_counter_stamps: None,
            counters: BTreeMap::new(),
            designations: crate::state::SharedDesignationSet::new(),
            provenance: ObjectProvenance::created(id, engine.state.next_event),
            created_at: timestamp,
            entered_location_at: timestamp,
        }),
        placement: RegionPlacement::Top,
    });
    Ok(())
}
