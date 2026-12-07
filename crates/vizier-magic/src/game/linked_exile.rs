use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, Duration, EffectId, EffectKind, EffectKindId, EffectState, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, RegionPlacement, RelationEndpoint, RelationKind,
    RelationState, RuleTag, RulesSource, ScheduledEffect, StackAbilityState, TargetRef, TypedValue,
    ZoneChangeContext, ZoneChangeRequest, ZoneKind, propose_zone_changes,
};

#[path = "linked_exile_delayed.rs"]
pub(super) mod delayed;
#[path = "linked_exile_move.rs"]
mod movement;
#[path = "linked_exile_return_auras.rs"]
mod return_auras;
use movement::begin_group;

pub(super) const LINKED_EXILE_RULE: RuleTag = RuleTag(702_027);
pub(super) const LINKED_EXILE_RETURN_OPERATION: EffectKindId = EffectKindId(8);
pub(super) const TARGET_EXILE_RULE: RuleTag = RuleTag(702_028);
pub(super) const TARGET_EXILE_RETURN_OPERATION: EffectKindId = EffectKindId(9);
pub(super) const RETAINED_EXILE_RULE: RuleTag = RuleTag(702_030);
pub(super) const RETAINED_EXILE_OPERATION: EffectKindId = EffectKindId(10);

pub(super) fn begin(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    include_attached_auras_and_untap_release: bool,
    require_live_source: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    begin_group(
        engine,
        effect_ids,
        ability,
        target,
        include_attached_auras_and_untap_release,
        (
            if include_attached_auras_and_untap_release {
                LINKED_EXILE_RULE
            } else {
                TARGET_EXILE_RULE
            },
            if include_attached_auras_and_untap_release {
                LINKED_EXILE_RETURN_OPERATION
            } else {
                TARGET_EXILE_RETURN_OPERATION
            },
            require_live_source,
        ),
    )
}

pub(super) fn begin_retained(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    begin_group(
        engine,
        effect_ids,
        ability,
        target,
        false,
        (RETAINED_EXILE_RULE, RETAINED_EXILE_OPERATION, false),
    )
}

pub(super) fn sacrifice_and_return_plan(
    engine: &MagicEngine,
    target: &TargetRef,
    actor: PlayerId,
) -> Result<Option<super::command::ConditionalZoneMovePlan>, EngineFault> {
    let TargetRef::Object(source) = target else {
        return Ok(None);
    };
    let Some(request) = super::sacrifice::request(engine, target)? else {
        return Ok(None);
    };
    Ok(Some(super::command::ConditionalZoneMovePlan::Single {
        request,
        then: vec![
            super::command::ConditionalZoneMoveFollowup::ReleaseLinkedExiles {
                source: *source,
                actor,
            },
        ],
    }))
}

pub(super) fn retained_return_requests(
    state: &MagicState,
    source: ObjectId,
    actor: PlayerId,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut returning = state
        .active_effects()
        .filter(|(_, effect)| retained_marker_for_source(state, effect, source))
        .flat_map(|(_, effect)| match &effect.kind {
            EffectKind::Scheduled(scheduled) => scheduled.tracked.iter(),
            _ => unreachable!("retained linked-exile marker"),
        })
        .filter_map(|reference| match reference {
            ObjectReference::Live(object) if object_is_in_exile(state, *object) => Some(*object),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .map(|object| {
            let owner = super::query::owner(state, object).ok_or(EngineFault::CreatureOwner)?;
            Ok(ZoneChangeRequest::move_to(
                object,
                state.active_game_id(),
                super::query::location(state, ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                super::actions::permanent(owner, state.next_timestamp, false),
            )
            .with_battlefield_actor(actor))
        })
        .collect::<Result<Vec<_>, _>>()?;
    returning.sort_unstable_by_key(|request| request.object);
    returning.dedup_by_key(|request| request.object);
    Ok(returning)
}

pub(super) fn retained_removal_mutations(
    state: &MagicState,
    source: ObjectId,
) -> Vec<MagicEventKind> {
    state
        .active_effects()
        .filter(|(_, effect)| retained_marker_for_source(state, effect, source))
        .map(|(effect, before)| MagicEventKind::EffectRemoved {
            effect,
            before: before.clone(),
        })
        .collect()
}

fn retained_marker_for_source(state: &MagicState, effect: &EffectState, source: ObjectId) -> bool {
    let EffectKind::Scheduled(scheduled) = &effect.kind else {
        return false;
    };
    if scheduled.operation != RETAINED_EXILE_OPERATION
        || scheduled.event_kind != RETAINED_EXILE_RULE
    {
        return false;
    }
    match &effect.source {
        RulesSource::Object(ObjectReference::Live(object)) => *object == source,
        RulesSource::Object(ObjectReference::LastKnown(last_known)) => state
            .last_known
            .get(*last_known)
            .is_some_and(|snapshot| snapshot.object.id == source),
        RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => false,
    }
}

pub(super) fn release_mutations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let Some((effect_id, effect, scheduled, primary_lki)) =
        state.active_effects().find_map(|(effect_id, effect)| {
            let EffectKind::Scheduled(scheduled) = &effect.kind else {
                return None;
            };
            let [TypedValue::Object(ObjectReference::LastKnown(primary_lki))] =
                effect.captured.as_slice()
            else {
                return None;
            };
            let target_only = scheduled.operation == TARGET_EXILE_RETURN_OPERATION
                && scheduled.event_kind == TARGET_EXILE_RULE;
            let linked_group = scheduled.operation == LINKED_EXILE_RETURN_OPERATION
                && scheduled.event_kind == LINKED_EXILE_RULE;
            // This marker cannot return anything after its sole target leaves
            // exile, including a token ceasing to exist. Retire it at that
            // boundary instead of keeping a reference until the source leaves.
            let target_gone = match scheduled.tracked.as_slice() {
                [ObjectReference::Live(target)] => !object_is_in_exile(state, *target),
                [ObjectReference::LastKnown(_)] => true,
                _ => false,
            };
            ((target_only || linked_group)
                && !scheduled.tracked.is_empty()
                && (target_only && target_gone || source_released(state, effect)))
            .then_some((effect_id, effect, scheduled, *primary_lki))
        })
    else {
        return Ok(Vec::new());
    };
    release_group(
        state,
        pack,
        rules,
        effect_id,
        effect,
        scheduled,
        primary_lki,
    )
}

fn release_group(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    effect_id: EffectId,
    effect: &EffectState,
    scheduled: &ScheduledEffect,
    primary_lki: crate::state::LastKnownId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let remove_only = || {
        vec![MagicEventKind::EffectRemoved {
            effect: effect_id,
            before: effect.clone(),
        }]
    };
    let Some(ObjectReference::Live(primary)) = scheduled.tracked.first() else {
        return Ok(remove_only());
    };
    if !object_is_in_exile(state, *primary) {
        return Ok(remove_only());
    }
    let owner = super::query::owner(state, *primary).ok_or(EngineFault::CreatureOwner)?;
    let counters = (scheduled.operation == LINKED_EXILE_RETURN_OPERATION)
        .then(|| {
            state
                .last_known
                .get(primary_lki)
                .map(|snapshot| snapshot.object.counters.clone())
        })
        .flatten();
    let Some(mut request) = return_request(state, pack, rules, *primary, owner, counters)? else {
        return Ok(remove_only());
    };
    if let Some(actor) = effect.controller {
        request = request.with_battlefield_actor(actor);
    }
    let context = ZoneChangeContext {
        catalog: pack.catalog(),
        characteristic_rules: rules,
    };
    let primary_batch =
        propose_zone_changes(state, &context, &[request]).map_err(|_| EngineFault::ZoneChange)?;
    let Some(successor) = primary_batch
        .transitions
        .first()
        .and_then(|transition| transition.successors.first())
    else {
        return Ok(remove_only());
    };
    let primary_successor = successor.object.id;
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &primary_batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut events = vec![MagicEventKind::ZoneChanged(primary_batch)];
    // The primary enters first. Its resulting characteristics and controller
    // determine which of the linked Auras can enter attached to it.
    let requests = return_auras::requests(
        &preview,
        pack,
        rules,
        &scheduled.tracked,
        primary_successor,
        effect.controller,
    )?;
    if !requests.is_empty() {
        let batch = propose_zone_changes(&preview, &context, &requests)
            .map_err(|_| EngineFault::ZoneChange)?;
        let auras = batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .filter(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
            .map(|successor| successor.object.id)
            .collect::<Vec<_>>();
        crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
            .map_err(|_| EngineFault::ZoneChange)?;
        events.push(MagicEventKind::ZoneChanged(batch));
        let ids = preview
            .relations()
            .next_ids_with_limit(auras.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)?;
        events.extend(ids.into_iter().zip(auras).map(|(id, aura)| {
            MagicEventKind::RelationCreated(RelationState {
                id,
                game: state.active_game_id(),
                kind: RelationKind::Attachment,
                from: RelationEndpoint::Object(aura),
                to: RelationEndpoint::Object(primary_successor),
                source: RulesSource::Object(ObjectReference::Live(aura)),
                created_at: state.next_timestamp,
                duration: Duration::WhileSource(ObjectReference::Live(aura)),
            })
        }));
    }
    let before = preview
        .active_effects()
        .find_map(|(id, effect)| (id == effect_id).then(|| effect.clone()))
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    events.push(MagicEventKind::EffectRemoved {
        effect: effect_id,
        before,
    });
    Ok(events)
}

fn source_released(state: &MagicState, effect: &EffectState) -> bool {
    let target_only = matches!(&effect.kind, EffectKind::Scheduled(scheduled) if scheduled.operation == TARGET_EXILE_RETURN_OPERATION);
    match &effect.source {
        RulesSource::Object(ObjectReference::LastKnown(_)) => true,
        RulesSource::Object(ObjectReference::Live(source)) => {
            let Some(ObjectRole::Permanent(permanent)) =
                state.objects().get(*source).map(|object| &object.role)
            else {
                return true;
            };
            !target_only && !permanent.tapped && permanent.tap_state_epoch > effect.created_at
        }
        RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => false,
    }
}

fn return_request(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: ObjectId,
    owner: vizier_core::PlayerId,
    noted_counters: Option<crate::state::CounterBag>,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let query = super::query::context::RulesQuery::new(state, pack, rules);
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let Some(mut request) = super::zone_move::plan_with_tapped(
        query,
        &TargetRef::Object(object),
        battlefield,
        owner,
        noted_counters.is_some(),
    )?
    else {
        return Ok(None);
    };
    if let Some(noted) = noted_counters {
        let crate::state::ZoneDestination::Move { counters, .. } = &mut request.destination else {
            return Err(EngineFault::ZoneChange);
        };
        for (kind, count) in noted {
            let current = counters
                .entry(kind)
                .or_insert(vizier_core::CheckedI64::ZERO);
            *current = current
                .checked_add(count)
                .map_err(|_| EngineFault::ZoneChange)?;
        }
    }
    Ok(Some(request))
}

fn object_is_in_exile(state: &MagicState, object: ObjectId) -> bool {
    state.objects().get(object).is_some_and(|object| {
        state
            .instances
            .get(object.game)
            .and_then(|game| game.regions.get(object.location.region))
            .is_some_and(|region| region.kind == ZoneKind::Exile)
    })
}

#[cfg(test)]
#[path = "linked_exile_planeswalker_tests.rs"]
pub(super) mod planeswalker_tests;
