//! Construct the native card for a verified public named-conjure instruction.

use std::collections::BTreeMap;

use vizier_content_magic::{AbilityDefId, CardDefId, named_conjure};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::core_action_plan::CoreActionSource;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, FaceOrientation, FaceState, MagicEventKind,
    ObjectLocation, ObjectProvenance, ObjectRole, ObjectState, PlayerParticipation,
    RegionPlacement, Representation, VirtualObjectKind, ZoneKind,
};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    player: PlayerId,
    ability: AbilityDefId,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if source.controller != player
        || !query
            .active_game()
            .players
            .get(&player)
            .is_some_and(|state| state.participation == PlayerParticipation::Playing)
    {
        return Err(EngineFault::TriggerPlayer);
    }
    let invocation = query
        .reference_object(&source.stack_object)
        .and_then(|object| match &object.role {
            ObjectRole::StackAbility(invocation) => Some(invocation),
            _ => None,
        })
        .filter(|invocation| invocation.definition == ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    let definition = engine
        .pack
        .catalog()
        .ability(invocation.definition)
        .filter(|ability| ability.programs.resolution == Some(source.program))
        .and_then(|ability| ability.named_conjure_definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let hand = query
        .optional_location(ZoneKind::Hand, Some(player))
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    // The verified action is a whole single-effect trigger.
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?[0];
    pending.push(MagicEventKind::ObjectCreated {
        object: card(engine, id, definition, player, hand).ok_or(EngineFault::AbilityDefinition)?,
        placement: RegionPlacement::Top,
    });
    Ok(())
}

/// A stack-resolution marker can commit before this planned creation.
pub(super) fn seal_creation(object: &mut ObjectState, event: EventSeq) {
    if let Representation::CardLike(card) = &mut object.representation
        && let CardSubstrate::Virtual {
            kind: VirtualObjectKind::Conjured,
            created_by,
            ..
        } = &mut card.substrate
    {
        *created_by = event;
        object.provenance.created_by = event;
    }
}

pub(super) fn card(
    engine: &MagicEngine,
    id: ObjectId,
    definition: CardDefId,
    owner: PlayerId,
    location: ObjectLocation,
) -> Option<ObjectState> {
    let face = named_conjure::default_face(engine.pack.catalog(), definition)?;
    let timestamp = engine.state.next_timestamp;
    let event = engine.state.next_event;
    Some(ObjectState {
        id,
        game: engine.state.active_game_id(),
        location,
        representation: Representation::CardLike(CardLikeRepresentation {
            substrate: CardSubstrate::Virtual {
                definition,
                owner,
                kind: VirtualObjectKind::Conjured,
                created_by: event,
            },
            face: FaceState {
                face: face.id,
                face_down: None,
                orientation: FaceOrientation::Normal,
                cast_method: None,
                mask_payment: None,
            },
            copy: None,
        }),
        role: ObjectRole::ZoneCard,
        keyword_counter_stamps: None,
        counters: BTreeMap::new(),
        designations: Vec::new(),
        provenance: ObjectProvenance::created(id, event),
        created_at: timestamp,
        entered_location_at: timestamp,
    })
}
