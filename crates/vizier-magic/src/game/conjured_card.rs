//! Construct the native cards that a conjure creates.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_rules::ConjureZone;

use super::core_action_plan::CoreActionSource;
use super::entry_restriction::Entrant;
use super::perpetual::PerpetualRequest;
use super::{EngineFault, MagicEngine};
use crate::state::perpetual::{PerpetualChange, is_record};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, FaceOrientation, FaceState, MagicEventKind,
    ObjectLocation, ObjectProvenance, ObjectReference, ObjectRole, ObjectState,
    PlayerParticipation, RegionPlacement, Representation, VirtualObjectKind, ZoneKind,
};

/// The definition that the resolving ability or spell links.
fn linked_definition(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    which: u8,
) -> Option<CardDefId> {
    let query = engine.rules_query();
    let object = query.reference_object(&source.stack_object)?;
    let ability = if let ObjectRole::StackAbility(invocation) = &object.role {
        engine.pack.catalog().ability(invocation.definition)?
    } else {
        engine.spell_ability(object.id)?
    };
    // A modal ability resolves the program of the chosen mode.
    let resolves = ability.programs.resolution == Some(source.program)
        || ability.mode_choice.as_ref().is_some_and(|choice| {
            choice
                .modes
                .iter()
                .any(|mode| mode.program == source.program)
        });
    resolves
        .then(|| ability.named_conjure_definitions.get(usize::from(which)))
        .flatten()
        .copied()
}

/// `count` new cards of the linked definition, owned by `player`. The work
/// is linear in the events of this resolution and in `count`.
pub(super) fn plan_cards(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    (player, count, zone, which): (PlayerId, u16, ConjureZone, u8),
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if count == 0
        || !query
            .active_game()
            .players
            .get(&player)
            .is_some_and(|state| state.participation == PlayerParticipation::Playing)
    {
        return Ok(());
    }
    let definition =
        linked_definition(engine, source, which).ok_or(EngineFault::AbilityDefinition)?;
    let location = location(engine, player, zone)?;
    let mut created = Vec::with_capacity(usize::from(count));
    for id in new_ids(engine, pending, usize::from(count))? {
        let mut object =
            card(engine, id, definition, player, location).ok_or(EngineFault::AbilityDefinition)?;
        if let Some((tapped, _)) = zone.entry() {
            enter(engine, &mut object, definition, player, tapped)?;
            // A conjured card was not cast, so a rule can exile it.
            if engine
                .rules_query()
                .uncast_entry_exiled(player, Entrant::Created(&object))?
            {
                let exile = engine
                    .rules_query()
                    .optional_location(ZoneKind::Exile, None)
                    .ok_or(EngineFault::InvalidResolutionEffect)?;
                object = card(engine, object.id, definition, player, exile)
                    .ok_or(EngineFault::AbilityDefinition)?;
            }
        }
        created.push(MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        });
    }
    // The defending player of each attacker is chosen as for a token that
    // enters attacking (rule 508.4).
    let combat = if let Some((_, true)) = zone.entry() {
        super::token_attacking::plan(
            engine,
            player,
            super::evaluator::TokenAttack::Chosen,
            pending,
            &entered(&created),
        )?
    } else {
        Vec::new()
    };
    pending.extend(created);
    pending.extend(combat);
    Ok(())
}

/// The created cards that are permanents, which alone can attack.
fn entered(created: &[MagicEventKind]) -> Vec<MagicEventKind> {
    created
        .iter()
        .filter(|event| {
            matches!(event, MagicEventKind::ObjectCreated { object, .. }
                if matches!(object.role, ObjectRole::Permanent(_)))
        })
        .cloned()
        .collect()
}

/// The new card enters the battlefield as a permanent, with what its own
/// abilities and the permanents there say about its entry (rules 122.6a and
/// 614.12). The catalog refuses a card whose entry needs a choice.
fn enter(
    engine: &MagicEngine,
    object: &mut ObjectState,
    definition: CardDefId,
    controller: PlayerId,
    tapped: bool,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let catalog = engine.pack.catalog();
    let face = catalog
        .card(definition)
        .and_then(|card| catalog.face(card.default_face))
        .ok_or(EngineFault::AbilityDefinition)?;
    let timestamp = engine.state.next_timestamp;
    let abilities = query.entering_abilities_of_creation(object, face.abilities.clone())?;
    let mut counters =
        query.entry_counters_for_abilities(&abilities, None, None, controller, Some(object.id))?;
    if let Some(loyalty) = super::planeswalker_loyalty::starting_loyalty(face.loyalty.as_ref())?
        && loyalty > crate::state::GameInt::ZERO
    {
        counters.insert(crate::state::LOYALTY_COUNTER, loyalty);
    }
    let defense = super::battle::printed_defense(face.defense.as_ref())?;
    super::battle::add_entry_counters(&mut counters, defense);
    object.keyword_counter_stamps =
        crate::state::keyword_counter_stamps::initial(&counters, timestamp);
    object.counters = counters;
    object.role = super::actions::permanent(controller, timestamp, false);
    let tapped = query
        .entry_tap_by_rule(controller, Entrant::Created(object))?
        .apply(
            tapped || query.entry_abilities_enter_tapped(object.id, &face.abilities, controller)?,
        );
    if let ObjectRole::Permanent(permanent) = &mut object.role {
        permanent.set_tapped(tapped, timestamp);
    }
    Ok(())
}

fn location(
    engine: &MagicEngine,
    player: PlayerId,
    zone: ConjureZone,
) -> Result<ObjectLocation, EngineFault> {
    let (zone, owner) = match zone {
        ConjureZone::Hand => (ZoneKind::Hand, Some(player)),
        ConjureZone::Graveyard => (ZoneKind::Graveyard, Some(player)),
        ConjureZone::LibraryTop => (ZoneKind::Library, Some(player)),
        ConjureZone::Battlefield
        | ConjureZone::BattlefieldTapped
        | ConjureZone::BattlefieldAttacking
        | ConjureZone::BattlefieldTappedAttacking => (ZoneKind::Battlefield, None),
    };
    engine
        .rules_query()
        .optional_location(zone, owner)
        .ok_or(EngineFault::InvalidResolutionEffect)
}

/// Identities for `count` new objects. Earlier instructions of this
/// resolution may create objects too.
fn new_ids(
    engine: &MagicEngine,
    pending: &[MagicEventKind],
    count: usize,
) -> Result<Vec<ObjectId>, EngineFault> {
    let reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::ObjectCreated { .. }))
        .count();
    let ids = engine
        .state
        .objects()
        .next_ids_with_limit(reserved + count, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    Ok(ids.into_iter().skip(reserved).collect())
}

/// Double team: the controller of the ability conjures a duplicate of its
/// source into their hand, then both perpetually lose double team. A token is
/// no card, so nothing happens to it.
pub(super) fn plan_double_team(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let creature = engine
        .rules_query()
        .reference_object(&source.stack_object)
        .and_then(|object| match &object.role {
            ObjectRole::StackAbility(invocation) => Some(invocation.source.clone()),
            _ => None,
        })
        .ok_or(EngineFault::AbilityDefinition)?;
    plan_duplicates(
        engine,
        (source.controller, &[creature], 1, ConjureZone::Hand),
        true,
        pending,
    )
}

/// The card of a duplicate of this object. A copy effect gives the duplicate
/// the card of the copied name (rule 707.2). A token and a face-down object
/// give none.
fn duplicate_definition(engine: &MagicEngine, original: &ObjectState) -> Option<CardDefId> {
    let card = original.representation.card_like()?;
    if card.face.face_down.is_some() {
        return None;
    }
    match &card.copy {
        Some(copy) => engine
            .pack
            .catalog()
            .definition_for_name(copy.copiable.name),
        None => card.card_definition(),
    }
}

/// `count` new cards for each object, duplicates of its card with the perpetual
/// record of the original. With double team, the original and the duplicate
/// lose it. Work is linear in the new cards and in the events of this
/// resolution.
pub(super) fn plan_duplicates(
    engine: &MagicEngine,
    (player, objects, count, zone): (PlayerId, &[ObjectReference], u16, ConjureZone),
    lose_double_team: bool,
    pending: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    // The entry rules of a card that the pack does not name in advance are
    // unknown, so no duplicate enters the battlefield.
    if zone.entry().is_some()
        || objects.len().saturating_mul(usize::from(count))
            > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if !query
        .active_game()
        .players
        .get(&player)
        .is_some_and(|state| state.participation == PlayerParticipation::Playing)
    {
        return Ok(());
    }
    let location = location(engine, player, zone)?;
    for reference in objects {
        let Some(original) = query.reference_object(reference) else {
            continue;
        };
        let Some(definition) = duplicate_definition(engine, original) else {
            continue;
        };
        // The record follows the card to the zone where it is now.
        let current = match query.current_reference(reference) {
            Some(ObjectReference::Live(id)) => engine.state.objects().get(id),
            Some(ObjectReference::LastKnown(_)) | None => None,
        };
        let mut record = current
            .unwrap_or(original)
            .designations
            .iter()
            .filter(|row| is_record(row.kind))
            .cloned()
            .collect::<Vec<_>>();
        if lose_double_team {
            PerpetualChange::LoseDoubleTeam
                .record(&mut record, engine.state.next_timestamp)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            super::perpetual::plan(
                engine,
                std::slice::from_ref(reference),
                &PerpetualRequest::LoseDoubleTeam,
                pending,
            )?;
        }
        for id in new_ids(engine, pending, usize::from(count))? {
            let mut object = card(engine, id, definition, player, location)
                .ok_or(EngineFault::AbilityDefinition)?;
            object.designations.replace_from_vec(&record);
            pending.push(MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement: RegionPlacement::Top,
            });
        }
    }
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
    // The catalog admits a named conjure only of a plain card. A duplicate
    // can be of a card with several faces, which enters on its default face.
    let face = engine.pack.catalog().card(definition)?.default_face;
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
        designations: crate::state::SharedDesignationSet::new(),
        provenance: ObjectProvenance::created(id, event),
        created_at: timestamp,
        entered_location_at: timestamp,
    })
}
