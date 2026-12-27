//! Resolution of a mandatory Aura reassignment.

use std::collections::BTreeSet;

use vizier_core::ObjectId;

use super::attached_object_move::{attachment, rehome_attachment};
use super::command::{BoundaryPlan, faulted};
use super::resolve::{start_resolving, stop_resolving};
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    Duration, MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, RelationKind,
    RelationState, RulesSource, TargetRef, ZoneChangeRequest,
};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    aura: &TargetRef,
    target: &TargetRef,
) -> MagicOutcome {
    resolve_with_stack_exit(
        engine,
        meta,
        stack_object,
        source,
        aura,
        target,
        ZoneChangeRequest::retire(stack_object),
    )
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    aura: &TargetRef,
    target: &TargetRef,
) -> MagicOutcome {
    let Some(owner) = engine.owner(spell_object) else {
        return faulted(super::EngineFault::SpellOwner);
    };
    let stack_exit = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => return faulted(error),
    };
    resolve_with_stack_exit(
        engine,
        meta,
        spell_object,
        ObjectReference::Live(spell_object),
        aura,
        target,
        stack_exit,
    )
}

pub(super) fn resolve_source(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    target: &TargetRef,
) -> MagicOutcome {
    let after = match source_events(engine, &source, target) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    commit(
        engine,
        meta,
        stack_object,
        source,
        after,
        ZoneChangeRequest::retire(stack_object),
    )
}

/// The attachment rule produces the same mutations for ordinary and resumable IR resolution.
pub(super) fn source_events(
    engine: &MagicEngine,
    source: &ObjectReference,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    let ObjectReference::Live(attachment_source) = source else {
        return Ok(Vec::new());
    };
    if !is_phased_in_permanent(engine, *attachment_source) {
        return Ok(Vec::new());
    }
    if let TargetRef::Player(player) = target {
        return player_events(engine, *attachment_source, *player);
    }
    let TargetRef::Object(target) = target else {
        return Ok(Vec::new());
    };
    if !legal_source_attachment(engine, *attachment_source, *target) {
        return Ok(Vec::new());
    }
    object_events(engine, *attachment_source, *target)
}

/// The relations that end when each listed permanent becomes unattached (rule
/// 701.3d). A permanent that is not attached, or that is gone or phased out,
/// gives none. The work is one pass of the relations.
pub(super) fn unattach_events(
    engine: &MagicEngine,
    attachments: &[ObjectReference],
) -> Vec<MagicEventKind> {
    let leaving = attachments
        .iter()
        .filter_map(|attachment| match attachment {
            ObjectReference::Live(member) if is_phased_in_permanent(engine, *member) => {
                Some(*member)
            }
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .collect::<BTreeSet<_>>();
    engine
        .state
        .relations()
        .iter()
        .filter(|(_, relation)| {
            relation.kind == RelationKind::Attachment
                && matches!(relation.from, RelationEndpoint::Object(from) if leaving.contains(&from))
        })
        .map(|(_, relation)| MagicEventKind::RelationRemoved {
            relation: relation.id,
            before: relation.clone(),
        })
        .collect()
}

/// Each member of the set that can legally be attached to the host moves there
/// (rules 701.3a, 701.3b). A member that is already there does not move. All
/// new attachments are one change, and each has a new timestamp (rule 613.7e).
///
/// Work: one pass of the relations for the whole set.
pub(super) fn set_events(
    engine: &MagicEngine,
    attachments: &[ObjectReference],
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    let (endpoint, host) = match target {
        TargetRef::Object(object) => (RelationEndpoint::Object(*object), Ok(*object)),
        TargetRef::Player(player) => (RelationEndpoint::Player(*player), Err(*player)),
        TargetRef::Team(_) => return Ok(Vec::new()),
    };
    let mut moving = BTreeSet::new();
    for attachment in attachments {
        let ObjectReference::Live(member) = attachment else {
            continue;
        };
        if !is_phased_in_permanent(engine, *member) {
            continue;
        }
        let legal = match host {
            Ok(object) => legal_source_attachment(engine, *member, object),
            Err(player) => legal_player_attachment(engine, *member, player)?,
        };
        if legal {
            moving.insert(*member);
        }
    }
    let mut removals = Vec::new();
    for (id, relation) in engine.state.relations().iter() {
        if relation.kind != RelationKind::Attachment {
            continue;
        }
        let RelationEndpoint::Object(member) = relation.from else {
            continue;
        };
        if relation.to == endpoint {
            moving.remove(&member);
        } else if moving.contains(&member) {
            removals.push((id, relation.clone()));
        }
    }
    let mut allocation = engine.state.relations().allocation().clone();
    let mut events = Vec::with_capacity(removals.len() + moving.len());
    for (id, before) in removals {
        allocation
            .remove(id)
            .map_err(|_| super::EngineFault::Arena)?;
        events.push(MagicEventKind::RelationRemoved {
            relation: id,
            before,
        });
    }
    let ids = allocation
        .next_ids_with_limit(moving.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| super::EngineFault::Arena)?;
    events.extend(ids.into_iter().zip(moving).map(|(id, member)| {
        MagicEventKind::RelationCreated(RelationState {
            id,
            game: engine.state.active_game_id(),
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(member),
            to: endpoint,
            source: RulesSource::Object(ObjectReference::Live(member)),
            created_at: engine.state.next_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(member)),
        })
    }));
    Ok(events)
}

fn is_phased_in_permanent(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.state.objects().get(object).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    )
}

/// An Aura follows its enchant ability. Other permanents follow the Equipment
/// rules (rules 701.3b, 702.5a and 301.5).
fn legal_source_attachment(engine: &MagicEngine, member: ObjectId, host: ObjectId) -> bool {
    let is_aura = engine
        .card_definition(member)
        .is_some_and(|id| engine.pack.is_aura(id));
    if is_aura {
        legal_attachment(engine, member, host)
    } else if became_aura(engine, member) {
        legal_form_attachment(engine, member, host)
    } else {
        legal_equipment_attachment(engine, member, host)
    }
}

/// An effect made the permanent an Aura; its card is none (rule 303.4).
fn became_aura(engine: &MagicEngine, member: ObjectId) -> bool {
    let aura = engine.pack.catalog().registries.subtypes.id_for("Aura");
    engine
        .current_characteristics(member)
        .is_ok_and(|current| aura.is_some_and(|id| current.type_line.subtypes.contains(&id)))
}

/// Such a permanent is attached by the enchant ability that the effect gave
/// it (rules 701.3a and 702.5).
fn legal_form_attachment(engine: &MagicEngine, aura: ObjectId, host: ObjectId) -> bool {
    let Ok(current) = engine.current_characteristics(aura) else {
        return false;
    };
    let enchant = current
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .find(|ability| {
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
        });
    enchant
        .and_then(|ability| ability.targets.first())
        .is_some_and(|target| {
            super::state_based::valid_aura_target(
                &engine.state,
                engine.query_environment(),
                aura,
                &target.predicate,
                RelationEndpoint::Object(host),
            )
            .is_ok_and(|legal| legal)
        })
}

/// Only an Aura can be attached to a player (rule 303.4).
fn legal_player_attachment(
    engine: &MagicEngine,
    aura: ObjectId,
    player: vizier_core::PlayerId,
) -> Result<bool, super::EngineFault> {
    let Some(ability) = engine.rules_query().aura_spell_ability(aura) else {
        return Ok(false);
    };
    let Some(spec) = ability.targets.first() else {
        return Ok(false);
    };
    let current = engine
        .current_characteristics(aura)
        .map_err(|_| super::EngineFault::Characteristics)?;
    let is_aura = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Aura")
        .is_some_and(|id| current.type_line.subtypes.contains(&id));
    Ok(is_aura
        && super::state_based::valid_aura_target(
            &engine.state,
            engine.query_environment(),
            aura,
            &spec.predicate,
            RelationEndpoint::Player(player),
        )?)
}

fn player_events(
    engine: &MagicEngine,
    aura: ObjectId,
    player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    if !legal_player_attachment(engine, aura, player)? {
        return Ok(Vec::new());
    }
    let old = attachment(engine, aura);
    if old
        .as_ref()
        .is_some_and(|old| old.to == RelationEndpoint::Player(player))
    {
        return Ok(Vec::new());
    }
    let relation = match old.as_ref() {
        Some(old) => {
            MagicEventKind::RelationCreated(super::attached_object_move::rehome_attachment_to(
                engine,
                old,
                aura,
                RelationEndpoint::Player(player),
            )?)
        }
        None => super::aura_resolution::player_attachment_event(engine, aura, player)?,
    };
    let mut events = old
        .map(|old| MagicEventKind::RelationRemoved {
            relation: old.id,
            before: old,
        })
        .into_iter()
        .collect::<Vec<_>>();
    events.push(relation);
    Ok(events)
}

fn object_events(
    engine: &MagicEngine,
    aura: ObjectId,
    target: ObjectId,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    match attachment(engine, aura) {
        Some(old) if old.to == RelationEndpoint::Object(target) => Ok(Vec::new()),
        Some(old) => {
            let relation = rehome_attachment(engine, &old, aura, target)?;
            Ok(vec![
                MagicEventKind::RelationRemoved {
                    relation: old.id,
                    before: old,
                },
                MagicEventKind::RelationCreated(relation),
            ])
        }
        None => Ok(vec![super::aura_resolution::attachment_event(
            engine, aura, target,
        )?]),
    }
}

pub(super) fn legal_equipment_attachment(
    engine: &MagicEngine,
    equipment: ObjectId,
    creature: ObjectId,
) -> bool {
    engine
        .rules_query()
        .can_attach_equipment(equipment, creature)
}

fn resolve_with_stack_exit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    aura: &TargetRef,
    target: &TargetRef,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    let (TargetRef::Object(aura), TargetRef::Object(target)) = (aura, target) else {
        return finish_without_attach(engine, meta, stack_object, source, stack_exit);
    };
    if !legal_attachment(engine, *aura, *target) {
        return finish_without_attach(engine, meta, stack_object, source, stack_exit);
    }
    let after = match object_events(engine, *aura, *target) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    commit(engine, meta, stack_object, source, after, stack_exit)
}

fn legal_attachment(engine: &MagicEngine, aura: ObjectId, target: ObjectId) -> bool {
    // A token has no card; its current types say what it is.
    let is_aura = engine.card_definition(aura).map_or_else(
        || became_aura(engine, aura),
        |definition| engine.pack.is_aura(definition),
    );
    if is_aura {
        return engine.rules_query().can_attach_aura(aura, target);
    }
    let source_is_permanent = engine
        .state
        .objects()
        .get(aura)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)));
    let target_is_permanent = matches!(
        engine
            .state
            .objects()
            .get(target)
            .map(|object| &object.role),
        Some(ObjectRole::Permanent(_))
    );
    if !source_is_permanent || !target_is_permanent {
        return false;
    }
    if !super::protection::protection_prevents_attachment(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        target,
        aura,
    )
    .is_ok_and(|protected| !protected)
    {
        return false;
    }
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    let land = engine.pack.catalog().registries.card_types.id_for("Land");
    let host = |card_type: Option<vizier_content_magic::CardTypeId>| {
        card_type.is_some_and(|card_type| {
            engine
                .current_characteristics(target)
                .is_ok_and(|current| current.type_line.card_types.contains(&card_type))
        })
    };
    let is = |name: &str| {
        engine.card_definition(aura).map_or_else(
            || {
                let subtype = engine.pack.catalog().registries.subtypes.id_for(name);
                engine.current_characteristics(aura).is_ok_and(|current| {
                    subtype.is_some_and(|id| current.type_line.subtypes.contains(&id))
                })
            },
            |definition| engine.pack.has_subtype(definition, name),
        )
    };
    is("Equipment") && host(creature) || is("Fortification") && host(land)
}

fn finish_without_attach(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    commit(engine, meta, stack_object, source, Vec::new(), stack_exit)
}

fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    mut after: Vec<MagicEventKind>,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(source),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![stack_exit]],
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}
