#[path = "token_copy_base_stats.rs"]
mod copy_base_stats;
#[path = "token_copy_characteristics.rs"]
mod copy_characteristics;
#[path = "token_embalm.rs"]
mod embalm;
#[path = "token_creation_hooks.rs"]
mod hooks;

use vizier_content_magic::{FaceDefId, TokenDefId};
use vizier_core::{ObjectId, PlayerId};

use super::evaluator::ProgramEffect;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, CopiableValues, CopyState, CounterBag, FaceOrientation,
    FaceState, MagicEventKind, ObjectProvenance, ObjectReference, ObjectRole, ObjectState,
    RegionPlacement, Representation, TargetRef, ZoneKind,
};

struct CopyEntry {
    copy: CopyState,
    counters: CounterBag,
}

#[cfg(any(test, feature = "performance-harness"))]
pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_after(engine, source, controller, definition, count, &[])
}

/// Reserve identities already allocated by earlier effects in this transaction.
pub(super) fn plan_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_batch(engine, source, controller, definition, count, pending, None)
}

fn plan_batch(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    pending: &[MagicEventKind],
    entry: Option<&CopyEntry>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if engine.pack.catalog().token(definition).is_none() {
        return Err(EngineFault::AbilityDefinition);
    }
    let reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::ObjectCreated { .. }))
        .count();
    vizier_engine::creation_batch::plan(
        &hooks::Hooks {
            engine,
            source,
            controller,
            definition,
            entry,
        },
        reserved,
        usize::from(count),
    )
}

/// Plan each token effect against the allocations already proposed in this batch.
pub(super) fn plan_effect(
    engine: &MagicEngine,
    source: &ObjectReference,
    effect: &ProgramEffect,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    match effect {
        ProgramEffect::JobSelect {
            definition,
            controller,
        }
        | ProgramEffect::TokenCreationWithSourceAttachment {
            definition,
            controller,
        } => super::living_weapon::plan(engine, source, *controller, *definition, pending),
        ProgramEffect::TokenCreationAttached {
            definition,
            controller,
            target,
        } => super::token_creation_attachment::plan(
            engine,
            source,
            *definition,
            *controller,
            target,
            pending,
        ),

        ProgramEffect::CreateToken {
            definition,
            creation_colors,
            controller,
            count,
            tapped,
            attacking,
        } => {
            let mut events = plan_after(engine, source, *controller, *definition, *count, pending)?;
            for event in &mut events {
                if let MagicEventKind::ObjectCreated { object, .. } = event {
                    if let Representation::CardLike(card) = &mut object.representation
                        && let CardSubstrate::Token {
                            creation_colors: colors,
                            ..
                        } = &mut card.substrate
                    {
                        *colors = *creation_colors;
                    }
                    if *tapped
                        && let crate::state::ObjectRole::Permanent(permanent) = &mut object.role
                    {
                        permanent.set_tapped(true, engine.state.next_timestamp);
                    }
                }
            }
            if *attacking {
                events.extend(super::token_attacking::plan(
                    engine,
                    source,
                    *controller,
                    &events,
                )?);
            }
            Ok(events)
        }
        ProgramEffect::Embalm {
            definition,
            controller,
            copied,
        } => embalm::plan(engine, source, *controller, *definition, copied, pending),
        ProgramEffect::CopyObjectTokens {
            definition,
            controller,
            copied,
            count,
        } => plan_copy_count_after(
            engine,
            source,
            *controller,
            *definition,
            (copied, *count),
            pending,
        ),
        ProgramEffect::CopyObjectWithBaseStats {
            token_characteristics,
            definition,
            controller,
            copied,
            power,
            toughness,
        } => copy_base_stats::plan(
            engine,
            source,
            *controller,
            *definition,
            (copied, (*power, *toughness)),
            *token_characteristics,
            pending,
        ),
        ProgramEffect::CreateCopyToken {
            definition,
            controller,
            target: TargetRef::Object(target),
        } => plan_copy_after(engine, source, *controller, *definition, *target, pending),
        _ => unreachable!("create-token effect dispatcher"),
    }
}

/// Copy the rules' copiable values, reserving identities from preceding effects.
pub(super) fn plan_copy_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    target: ObjectId,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_copy_reference_after(
        engine,
        source,
        controller,
        definition,
        &ObjectReference::Live(target),
        pending,
    )
}

pub(super) fn plan_copy_reference_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    target: &ObjectReference,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_copy_count_after(engine, source, controller, definition, (target, 1), pending)
}

fn plan_copy_count_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    copy: (&ObjectReference, u16),
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (target, count) = copy;
    if count == 0 {
        return Ok(Vec::new());
    }
    let object = engine
        .rules_query()
        .reference_object(target)
        .ok_or(EngineFault::Characteristics)?;
    let copiable = crate::state::copiable_values_for_object(
        object,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    plan_with_copiable_values(
        engine,
        source,
        controller,
        definition,
        count,
        pending,
        (target, copiable),
    )
}

fn plan_with_copiable_values(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    pending: &[MagicEventKind],
    values: (&ObjectReference, CopiableValues),
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (target, copiable) = values;
    let counters = engine.rules_query().entry_counters_for_abilities(
        &copiable.abilities,
        None,
        None,
        controller,
    )?;
    let entry = CopyEntry {
        copy: CopyState {
            copiable,
            copied_from: target.clone(),
            established_at: engine.state.next_timestamp,
        },
        counters,
    };
    let mut batch = plan_batch(
        engine,
        source,
        controller,
        definition,
        count,
        pending,
        Some(&entry),
    )?;
    let Some(MagicEventKind::ObjectCreated { object, .. }) = batch.first() else {
        return Ok(batch);
    };
    if copy_enters_tapped(engine, object)? {
        for event in &mut batch {
            let MagicEventKind::ObjectCreated { object, .. } = event else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            let ObjectRole::Permanent(permanent) = &mut object.role else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            permanent.set_tapped(true, object.entered_location_at);
        }
    }
    Ok(batch)
}

pub(super) fn apply_entry_copy(
    engine: &MagicEngine,
    object: &mut ObjectState,
    copy: CopyState,
) -> Result<(), EngineFault> {
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let Representation::CardLike(card) = &mut object.representation else {
        return Err(EngineFault::Characteristics);
    };
    object.counters = engine.rules_query().entry_counters_for_abilities(
        &copy.copiable.abilities,
        None,
        None,
        permanent.base_controller,
    )?;
    object.keyword_counter_stamps =
        crate::state::keyword_counter_stamps::initial(&object.counters, object.entered_location_at);
    card.copy = Some(Box::new(copy));
    let tapped = copy_enters_tapped(engine, object)?;
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    permanent.set_tapped(tapped, object.entered_location_at);
    Ok(())
}

pub(super) fn copy_enters_tapped(
    engine: &MagicEngine,
    object: &ObjectState,
) -> Result<bool, EngineFault> {
    let Some(copy) = object
        .representation
        .card_like()
        .and_then(|card| card.copy.as_deref())
    else {
        return Err(EngineFault::Characteristics);
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let controller = permanent.base_controller;
    let query = engine.rules_query();
    Ok(
        query.entry_abilities_enter_tapped(object.id, &copy.copiable.abilities, controller)?
            || query.permanent_types_enter_tapped_with_types(controller, || {
                query
                    .prospective_created_permanent(object)
                    .map(|current| current.type_line)
            })?,
    )
}

fn create_token(
    engine: &MagicEngine,
    id: ObjectId,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    entry: Option<&CopyEntry>,
) -> MagicEventKind {
    let timestamp = engine.state.next_timestamp;
    MagicEventKind::ObjectCreated {
        object: ObjectState {
            id,
            game: engine.state.active_game_id(),
            location: engine.location(ZoneKind::Battlefield, None),
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Token {
                    definition,
                    owner: controller,
                    created_by: source.clone(),
                    creation_colors: None,
                },
                face: FaceState {
                    face: FaceDefId::from_index(0),
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: entry.map(|entry| Box::new(entry.copy.clone())),
            }),
            role: super::actions::permanent(controller, timestamp, false),
            keyword_counter_stamps: entry.and_then(|entry| {
                crate::state::keyword_counter_stamps::initial(&entry.counters, timestamp)
            }),
            counters: entry
                .map(|entry| entry.counters.clone())
                .unwrap_or_default(),
            designations: Vec::new(),
            provenance: ObjectProvenance::created(id, engine.state.next_event),
            created_at: timestamp,
            entered_location_at: timestamp,
        },
        placement: RegionPlacement::Top,
    }
}
