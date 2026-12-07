//! Choosing and committing the attachment as part of a non-cast Aura entry.

use vizier_content_magic::{AbilityZone, PermanentType, TargetPredicate};
use vizier_core::ObjectId;

use super::query_environment::RulesEnvironment;
use super::{EngineFault, MagicEngine, Target};
use crate::state::{
    Duration, MagicState, ObjectReference, ObjectRole, RelationEndpoint, RelationKind,
    RelationState, RulesSource, TargetRef, ZoneChangeBatch, ZoneChangeRequest, ZoneKind,
};

fn arrival(batch: &ZoneChangeBatch, object: ObjectId) -> Option<ObjectId> {
    batch
        .transitions
        .iter()
        .find(|move_| move_.old_object == object)?
        .successors
        .iter()
        .find(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
        .map(|successor| successor.object.id)
}

pub(super) fn hosts(
    engine: &MagicEngine,
    request: &ZoneChangeRequest,
) -> Result<Vec<Target>, EngineFault> {
    let batch = engine
        .zone_batch(std::slice::from_ref(request))
        .map_err(|_| EngineFault::ZoneChange)?;
    let aura = arrival(&batch, request.object).ok_or(EngineFault::ZoneChange)?;
    let mut preview = engine.state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let queries = engine.query_environment();
    let query = queries.query(&preview);
    if query.object_has_permanent_type(aura, PermanentType::Creature)? {
        return Ok(Vec::new());
    }
    let Some(enchant) = query
        .aura_spell_ability(aura)
        .and_then(|ability| ability.targets.first())
    else {
        return Ok(Vec::new());
    };
    let zone = match &enchant.predicate {
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        } => ZoneKind::Graveyard,
        _ => ZoneKind::Battlefield,
    };
    let players = query.participating_players();
    let objects = if zone == ZoneKind::Battlefield {
        query.objects_in(query.location(zone, None)).to_vec()
    } else {
        players
            .iter()
            .flat_map(|&player| {
                query
                    .objects_in(query.location(zone, Some(player)))
                    .iter()
                    .copied()
            })
            .collect()
    };
    let mut result = Vec::new();
    for candidate in objects
        .into_iter()
        .map(Target::Object)
        .chain(players.into_iter().map(Target::Player))
    {
        if legal(
            &preview,
            queries,
            aura,
            &enchant.predicate,
            endpoint(candidate),
        )? {
            result.push(candidate);
        }
    }
    Ok(result)
}

fn endpoint(target: Target) -> RelationEndpoint {
    match target {
        Target::Object(object) => RelationEndpoint::Object(object),
        Target::Player(player) => RelationEndpoint::Player(player),
    }
}

fn legal(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: ObjectId,
    predicate: &TargetPredicate,
    host: RelationEndpoint,
) -> Result<bool, EngineFault> {
    let query = queries.query(state);
    if matches!(host, RelationEndpoint::Object(object) if object == aura
        || query.object(object).is_some_and(|object| matches!(&object.role,
            ObjectRole::Permanent(permanent) if permanent.phased_out)))
    {
        return Ok(false);
    }
    super::state_based::aura_target_legal(state, queries, aura, predicate, host, false)
}

pub(super) enum EntryBinding {
    Continue,
    Prohibited,
}

pub(super) fn bind(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    batch: &mut ZoneChangeBatch,
    old: ObjectId,
    host: &TargetRef,
) -> Result<EntryBinding, EngineFault> {
    let Some(aura) = arrival(batch, old) else {
        return Ok(EntryBinding::Continue);
    };
    let host = match host {
        TargetRef::Object(object) => RelationEndpoint::Object(*object),
        TargetRef::Player(player) => RelationEndpoint::Player(*player),
        TargetRef::Team(_) => return Err(EngineFault::InvalidResolutionEffect),
    };
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let query = queries.query(&preview);
    let Some(enchant) = query
        .aura_spell_ability(aura)
        .and_then(|ability| ability.targets.first())
    else {
        return Ok(EntryBinding::Continue);
    };
    if query.object_has_permanent_type(aura, PermanentType::Creature)?
        || !legal(&preview, queries, aura, &enchant.predicate, host)?
    {
        return Ok(EntryBinding::Prohibited);
    }
    let id = preview
        .relations()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    let reference = ObjectReference::Live(aura);
    batch.entry_attachment = Some(RelationState {
        id,
        game: query.address().game,
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(aura),
        to: host,
        source: RulesSource::Object(reference.clone()),
        created_at: state.next_timestamp,
        duration: Duration::WhileSource(reference),
    });
    Ok(EntryBinding::Continue)
}
