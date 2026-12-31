//! One temptation by the Ring (rules 701.54a-d): the count, the emblem, the
//! Ring-bearer and the event that says the temptation is complete.
//!
//! Work: linear in the emblems of the game. A player gets the emblem once,
//! and only that time reads the definitions of the pack.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_core::PlayerId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectProvenance,
    ObjectReference, ObjectRole, ObjectState, PerformedKeywordAction, PlayerParticipation,
    RegionPlacement, Representation, RulesSource, TypedValue, ZoneKind, emblem, ring,
};

/// The identities of the player's two records. No allocator of the engine
/// gives these numbers.
const COUNT_RECORD: u64 = 1 << 61;
const BEARER_RECORDS: u64 = 1 << 62;

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    bearer: Option<&ObjectReference>,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let state = query
        .active_game()
        .players
        .get(&player)
        .filter(|state| state.participation == PlayerParticipation::Playing)
        .ok_or(EngineFault::TriggerPlayer)?;
    let game = query.address().game;
    // The player has the emblem before they choose (rule 701.54c).
    if !crate::game::ring::has_emblem(query, player) {
        create_emblem(engine, player, pending)?;
    }
    let before = state.designations.clone();
    let mut after = before.clone();
    let count = ring::temptations(&before)
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let record = |id, kind, value| DesignationState {
        id: DesignationOccurrenceId(id),
        kind,
        slot: 0,
        value,
        source: RulesSource::Rule(ring::RULE),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
    };
    after.retain(|value| value.kind != ring::TEMPTATIONS);
    after.push(record(
        COUNT_RECORD,
        ring::TEMPTATIONS,
        TypedValue::Integer(crate::state::GameInt::new(count)),
    ));
    // A creature that left after the choice is no Ring-bearer (701.54a).
    let chosen = match bearer {
        Some(ObjectReference::Live(object)) => Some(*object).filter(|object| {
            engine
                .state
                .objects()
                .get(*object)
                .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
        }),
        Some(ObjectReference::LastKnown(_)) | None => None,
    };
    if let Some(object) = chosen {
        after.retain(|value| value.kind != ring::BEARER);
        after.push(record(
            BEARER_RECORDS | query.next_transaction().0,
            ring::BEARER,
            TypedValue::Object(ObjectReference::Live(object)),
        ));
    }
    pending.push(MagicEventKind::PlayerDesignationsChanged {
        game,
        player,
        before,
        after,
    });
    // This also happens when the player controls no creature (rule 701.54d).
    pending.push(MagicEventKind::KeywordActionPerformed {
        game,
        player,
        action: PerformedKeywordAction::RingTempts,
        amount: 0,
        object: None,
        other: None,
    });
    Ok(())
}

fn create_emblem(
    engine: &MagicEngine,
    player: PlayerId,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let catalog = engine.pack.catalog();
    let definition = catalog
        .id_for_local(&vizier_content_magic::ring_emblem_identity())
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
