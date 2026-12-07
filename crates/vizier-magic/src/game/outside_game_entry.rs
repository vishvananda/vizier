//! Enter an outside physical card without copying its match-owned component.

use std::collections::BTreeMap;

use vizier_core::PlayerId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    CardComponentId, CardLikeRepresentation, CardSubstrate, ComponentArrangement, EventTransaction,
    FaceOrientation, FaceState, MagicEventKind, MagicState, ObjectProvenance, ObjectRole,
    ObjectState, RegionPlacement, Representation, RuleTag, ZoneChangeRequest, ZoneKind,
};

pub(super) fn append(
    engine: &MagicEngine,
    events: &mut Vec<MagicEventKind>,
    player: PlayerId,
    component: CardComponentId,
) -> Result<(), EngineFault> {
    let mut state = engine.state.clone();
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut staged = Vec::new();
    for event in events.iter().cloned() {
        super::opening_hands::stage(&mut transaction, &mut staged, event, RuleTag(729))?;
    }
    let state = transaction.state();
    if state.component_owner(component) != Some(player) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let selected = state
        .components
        .get(component)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let event = match selected.current_object {
        None => create(engine, state, player, component)?,
        Some(object) => {
            let card = state
                .objects()
                .get(object)
                .and_then(|object| object.representation.card_like())
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            // A multi-component departure needs its component movement plan;
            // never substitute moving other physical cards for the chosen one.
            if card.components() != [component] {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            super::opening_hands::zone_event(
                state,
                engine,
                &[ZoneChangeRequest::move_to(
                    object,
                    state.active_game_id(),
                    engine.location(ZoneKind::Hand, Some(player)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )],
            )?
        }
    };
    super::opening_hands::stage(&mut transaction, &mut staged, event.clone(), RuleTag(729))?;
    events.push(event);
    Ok(())
}

pub(super) fn create(
    engine: &MagicEngine,
    state: &MagicState,
    player: PlayerId,
    component: CardComponentId,
) -> Result<MagicEventKind, EngineFault> {
    let definition = state
        .components
        .get(component)
        .ok_or(EngineFault::InvalidInFlightChoices)?
        .definition;
    let face = engine
        .pack
        .get(definition)
        .ok_or(EngineFault::SpellDefinition)?
        .default_face;
    let object = state
        .objects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?[0];
    Ok(MagicEventKind::ObjectCreated {
        object: ObjectState {
            id: object,
            game: state.active_game_id(),
            location: engine.location(ZoneKind::Hand, Some(player)),
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Components {
                    definition,
                    components: std::sync::Arc::new(vec![component]),
                    arrangement: ComponentArrangement::Single { component },
                },
                face: FaceState {
                    face,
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
            provenance: ObjectProvenance::created(object, state.next_event),
            created_at: state.next_timestamp,
            entered_location_at: state.next_timestamp,
        },
        placement: RegionPlacement::Top,
    })
}
