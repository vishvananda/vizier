use std::collections::BTreeSet;

use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, EffectKind, EffectKindId, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RelationEndpoint, RelationKind, RuleTag, RulesSource, ScheduledEffect, StackAbilityState,
    TargetRef, TypedValue, ZoneChangeBatch,
};

pub(super) const PHASING_RULE: RuleTag = RuleTag(702_026);
pub(super) const NEXT_TURN_PHASE_IN: crate::state::DesignationKindId =
    crate::state::DesignationKindId(11);
pub(super) const SOURCE_BOUND_PHASING_OPERATION: EffectKindId = EffectKindId(7);

pub(super) fn begin(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    phase_in_tapped: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let ObjectReference::Live(source) = &ability.source else {
        return Ok(Vec::new());
    };
    if !matches!(
        engine
            .state
            .objects()
            .get(*source)
            .map(|object| &object.role),
        Some(ObjectRole::Permanent(_))
    ) {
        return Ok(Vec::new());
    }
    let target = &crate::game::object_target(target)?;
    let Some(ObjectRole::Permanent(target_permanent)) = engine
        .state
        .objects()
        .get(*target)
        .map(|object| &object.role)
    else {
        return Ok(Vec::new());
    };
    if target_permanent.phased_out {
        return Ok(Vec::new());
    }

    let group = attachment_closure(engine.rules_query(), *target);
    if group.is_empty() {
        return Ok(Vec::new());
    }
    let marker = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let mut mutations = phase_out_mutations(engine, &group)?;
    mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: marker,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ObjectReference::Live(*source)),
        controller: Some(ability.controller),
        created_at: engine.state.next_timestamp,
        duration: crate::state::Duration::Permanent,
        program: ability.program,
        kind: EffectKind::Scheduled(ScheduledEffect {
            operation: SOURCE_BOUND_PHASING_OPERATION,
            event_kind: PHASING_RULE,
            armed_at: engine.state.next_event,
            tracked: group.iter().copied().map(ObjectReference::Live).collect(),
        }),
        captured: vec![TypedValue::Bool(phase_in_tapped)],
    })));
    Ok(mutations)
}

/// The state after the events that the same instruction has planned before a
/// phase out. The information that a phased permanent leaves behind is read
/// there, so a counter that was put first is part of it (rule 702.26b).
pub(super) fn state_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    planned: &[MagicEventKind],
) -> Result<crate::state::MagicState, EngineFault> {
    if planned.is_empty() {
        return Ok(engine.state.clone());
    }
    engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Object(source.clone()),
            crate::state::CauseRef::Rule(PHASING_RULE),
            vec![super::command::InitialMutation::Events(planned.to_vec())],
        )
        .map(|(state, _)| state)
}

pub(crate) fn phase_out_mutations(
    engine: &MagicEngine,
    group: &[ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    phase_out_mutations_for_state(engine, &engine.state, group)
}

pub(super) fn phase_out_mutations_for_state(
    engine: &MagicEngine,
    state: &crate::state::MagicState,
    group: &[ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    use crate::state::{
        DesignationState, Duration, LastKnownId, capture_object_information,
        object_information::LAST_AVAILABLE_INFORMATION,
    };
    let mut snapshots = Vec::with_capacity(group.len());
    let mut changes = Vec::new();
    for (offset, id) in group.iter().enumerate() {
        let object = state
            .objects()
            .get(*id)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let ObjectRole::Permanent(before) = &object.role else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if before.phased_out
            || object
                .designations
                .iter()
                .any(|value| value.kind == LAST_AVAILABLE_INFORMATION)
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let index = state
            .last_known
            .len()
            .checked_add(offset)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or(EngineFault::EffectIdentity)?;
        let snapshot = capture_object_information(
            state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
            state.next_event,
            LastKnownId::from_index(index),
        )
        .map_err(|_| EngineFault::InvalidResolutionEffect)?;
        let mut designations = object.designations.clone();
        let occurrence = state.free_designation(&designations);
        designations.push(DesignationState {
            id: occurrence,
            kind: LAST_AVAILABLE_INFORMATION,
            slot: 0,
            value: TypedValue::Object(ObjectReference::LastKnown(snapshot.id)),
            source: RulesSource::Rule(PHASING_RULE),
            created_at: state.next_timestamp,
            duration: Duration::Permanent,
        });
        snapshots.push(MagicEventKind::ObjectInformationCaptured(Box::new(
            snapshot,
        )));
        changes.push(MagicEventKind::ObjectDesignationsChanged {
            object: *id,
            before: object.designations.clone(),
            after: designations,
        });
        let mut after = before.clone();
        after.phased_out = true;
        changes.push(MagicEventKind::PermanentChanged {
            object: *id,
            before: before.clone(),
            after,
            tapped_by: None,
        });
    }
    // Observe the whole group before removing any pair. Indirectly phased
    // attachments and simultaneous blockers must see the same pre-event graph.
    snapshots.extend(changes);
    for (game, instance) in state.instances.iter() {
        for (flow, state) in instance.flows.iter() {
            if let Some(before) = &state.combat {
                let mut after = before.clone();
                for object in group {
                    super::regeneration::remove_from_combat(&mut after, *object);
                }
                if after != *before {
                    snapshots.push(MagicEventKind::CombatChanged {
                        game,
                        flow,
                        before: Some(before.clone()),
                        after: Some(after),
                    });
                }
            }
        }
    }
    Ok(snapshots)
}

/// Phase out every currently controlled permanent simultaneously, including
/// attachments that phase out indirectly. `state` is the staged state at this
/// operation, so earlier effects such as token creation are visible.
pub(super) fn phase_out_controlled_permanents_for_state(
    engine: &MagicEngine,
    state: &crate::state::MagicState,
    player: vizier_core::PlayerId,
    maximum: u16,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = super::query::RulesQuery::new(state, &engine.pack, &engine.characteristic_rules);
    if !query.player_is_playing(player) {
        return Ok(Vec::new());
    }
    let targets = query
        .rules_objects_in(query.location(crate::state::ZoneKind::Battlefield, None))
        .filter(|object| query.controller(*object) == Some(player))
        .collect::<Vec<_>>();
    let members: BTreeSet<_> = targets
        .iter()
        .flat_map(|target| attachment_closure(query, *target))
        .collect();
    if members.len() > usize::from(maximum) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    phase_out_until_next_turn_for_state(engine, state, &targets, player)
}

/// Phase out the permanents of a set and what is attached to them as one
/// group. Each phases in before the next untap step of the player who controls
/// the permanent that the set names (rule 702.26). One pass over the set and
/// its attachments.
pub(super) fn phase_out_objects_for_state(
    engine: &MagicEngine,
    state: &crate::state::MagicState,
    objects: &[crate::state::ObjectReference],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    use crate::state::{DesignationState, Duration, ObjectReference};
    let query = super::query::RulesQuery::new(state, &engine.pack, &engine.characteristic_rules);
    let battlefield = query.location(crate::state::ZoneKind::Battlefield, None);
    let mut group = Vec::new();
    let mut phase_in = std::collections::BTreeMap::new();
    for object in objects {
        // A permanent that left is not phased out (rule 608.2h).
        let ObjectReference::Live(object) = object else {
            continue;
        };
        let present = query.object(*object).is_some_and(|object| {
            object.location == battlefield
                && matches!(&object.role, crate::state::ObjectRole::Permanent(p) if !p.phased_out)
        });
        let Some(player) = query.controller(*object).filter(|_| present) else {
            continue;
        };
        for member in attachment_closure(query, *object) {
            if let std::collections::btree_map::Entry::Vacant(entry) = phase_in.entry(member) {
                entry.insert(player);
                group.push(member);
            }
        }
    }
    let mut mutations = phase_out_mutations_for_state(engine, state, &group)?;
    for mutation in &mut mutations {
        let MagicEventKind::ObjectDesignationsChanged { object, after, .. } = mutation else {
            continue;
        };
        let Some(player) = phase_in.get(object) else {
            continue;
        };
        let occurrence = state.free_designation(after);
        after.push(DesignationState {
            id: occurrence,
            kind: NEXT_TURN_PHASE_IN,
            slot: 0,
            value: TypedValue::Player(*player),
            source: RulesSource::Rule(PHASING_RULE),
            created_at: state.next_timestamp,
            duration: Duration::Permanent,
        });
    }
    Ok(mutations)
}

pub(super) fn phase_out_until_next_turn_mutations(
    engine: &MagicEngine,
    targets: &[ObjectId],
    phase_in_player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    phase_out_until_next_turn_for_state(engine, &engine.state, targets, phase_in_player)
}

pub(super) fn phase_out_until_next_turn_for_state(
    engine: &MagicEngine,
    state: &crate::state::MagicState,
    targets: &[ObjectId],
    phase_in_player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    use crate::state::{DesignationState, Duration};
    let query = super::query::RulesQuery::new(state, &engine.pack, &engine.characteristic_rules);
    let mut group = Vec::new();
    let mut seen = BTreeSet::new();
    for target in targets {
        for member in attachment_closure(query, *target) {
            if seen.insert(member) {
                group.push(member);
            }
        }
    }
    let mut mutations = phase_out_mutations_for_state(engine, state, &group)?;
    for mutation in &mut mutations {
        let MagicEventKind::ObjectDesignationsChanged { after, .. } = mutation else {
            continue;
        };
        let occurrence = state.free_designation(after);
        after.push(DesignationState {
            id: occurrence,
            kind: NEXT_TURN_PHASE_IN,
            slot: 0,
            value: TypedValue::Player(phase_in_player),
            source: RulesSource::Rule(PHASING_RULE),
            created_at: state.next_timestamp,
            duration: Duration::Permanent,
        });
    }
    Ok(mutations)
}

pub(super) fn next_turn_phase_in_mutations(
    state: &crate::state::MagicState,
    player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let result = next_turn_phase_in_candidates(state, player);
    if crate::state::verifying_memos() {
        assert_eq!(
            result,
            next_turn_phase_in_reference(state, player),
            "indexed phase-in must match the complete scan"
        );
    }
    result
}

fn next_turn_phase_in_candidates(
    state: &crate::state::MagicState,
    player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let objects = state.objects_with_designations_in(state.active_game_id());
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_phase_in_query(objects.len());
    let mut mutations = Vec::new();
    for id in objects {
        let Some(object) = state.active_object(id) else {
            continue;
        };
        if object.game != state.active_game_id()
            || !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
            || !object.designations.iter().any(|designation| {
                designation.kind == NEXT_TURN_PHASE_IN
                    && designation.value == TypedValue::Player(player)
            })
        {
            continue;
        }
        mutations.extend(phase_in_mutations(state, id, false)?);
    }
    Ok(mutations)
}

// Keep the previous full-match traversal as the independent selection oracle.
pub(super) fn next_turn_phase_in_reference(
    state: &crate::state::MagicState,
    player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for (id, object) in state.objects().iter() {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_phase_in_reference_object();
        if object.game != state.active_game_id()
            || !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
            || !object.designations.iter().any(|designation| {
                designation.kind == NEXT_TURN_PHASE_IN
                    && designation.value == TypedValue::Player(player)
            })
        {
            continue;
        }
        mutations.extend(phase_in_mutations(state, id, false)?);
    }
    Ok(mutations)
}

/// The permanent and what is attached to it, without a permanent that a rule
/// keeps from phasing out and what is attached to that one (rule 702.26g).
fn attachment_closure(query: super::query::RulesQuery<'_>, target: ObjectId) -> Vec<ObjectId> {
    use super::phasing_prohibition::cant_phase_out;
    if cant_phase_out(query, target) {
        return Vec::new();
    }
    let state = query.magic_state();
    let mut group = vec![target];
    let mut seen = BTreeSet::from([target]);
    let mut cursor = 0;
    while let Some(attached_to) = group.get(cursor).copied() {
        cursor += 1;
        let mut attached = state
            .relations()
            .iter()
            .filter_map(|(_, relation)| {
                if relation.kind != RelationKind::Attachment
                    || relation.to != RelationEndpoint::Object(attached_to)
                {
                    return None;
                }
                let RelationEndpoint::Object(object) = relation.from else {
                    return None;
                };
                matches!(
                    state.objects().get(object).map(|state| &state.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
                )
                .then_some(object)
                .filter(|object| !cant_phase_out(query, *object))
            })
            .collect::<Vec<_>>();
        attached.sort_unstable();
        for object in attached {
            if seen.insert(object) {
                group.push(object);
            }
        }
    }
    group
}

pub(super) fn source_departure_markers(
    state: &crate::state::MagicState,
    batch: &ZoneChangeBatch,
) -> Vec<EffectId> {
    if state.effects().is_empty() {
        return Vec::new();
    }
    let departing = batch
        .transitions
        .iter()
        .map(|transition| transition.old_object)
        .collect::<BTreeSet<_>>();
    state
        .effects()
        .iter()
        .filter(|(_, effect)| effect.game == batch.game)
        .filter_map(|(id, effect)| {
            let RulesSource::Object(ObjectReference::Live(source)) = &effect.source else {
                return None;
            };
            matches!(
                &effect.kind,
                EffectKind::Scheduled(scheduled)
                    if scheduled.operation == SOURCE_BOUND_PHASING_OPERATION
                        && scheduled.event_kind == PHASING_RULE
                        && departing.contains(source)
            )
            .then_some(id)
        })
        .collect()
}

pub(super) fn release_mutations(
    state: &crate::state::MagicState,
    markers: &[EffectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for marker in markers {
        let effect = state
            .effects()
            .get(*marker)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let EffectKind::Scheduled(scheduled) = &effect.kind else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let [TypedValue::Bool(phase_in_tapped)] = effect.captured.as_slice() else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if scheduled.operation != SOURCE_BOUND_PHASING_OPERATION
            || scheduled.event_kind != PHASING_RULE
            || scheduled.tracked.is_empty()
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        for (index, reference) in scheduled.tracked.iter().enumerate() {
            let ObjectReference::Live(object) = reference else {
                continue;
            };
            mutations.extend(phase_in_mutations(
                state,
                *object,
                index == 0 && *phase_in_tapped,
            )?);
        }
        mutations.push(MagicEventKind::EffectRemoved {
            effect: *marker,
            before: Box::new(effect.clone()),
        });
    }
    Ok(mutations)
}

/// Each phased-out creature phases in with what phased out because of it, as
/// [`phase_in_objects_for_state`] does it (rule 702.26c). One pass over the
/// battlefield.
pub(super) fn phase_in_creatures(engine: &MagicEngine) -> Result<Vec<MagicEventKind>, EngineFault> {
    let state = &engine.state;
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let creatures: Vec<_> = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|&id| is_phased_out(state, id) && engine.is_current_creature(id))
        .map(ObjectReference::Live)
        .collect();
    phase_in_objects_for_state(engine, state, &creatures)
}

/// Phase in each phased-out permanent of a list with what phased out
/// because of it (rules 702.26c and 702.26g). One pass over the live effects
/// and the relations for each permanent of the list and its attachments.
pub(super) fn phase_in_objects_for_state(
    engine: &MagicEngine,
    state: &crate::state::MagicState,
    objects: &[ObjectReference],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut markers = Vec::new();
    let mut returned = BTreeSet::new();
    let mut mutations = Vec::new();
    for object in objects {
        let Some(object) = phased_out_object(state, object) else {
            continue;
        };
        // A permanent that is out until a source leaves returns now with its
        // group, and the source has no more to return.
        let held = state.effects().iter().find(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Scheduled(scheduled)
                if scheduled.operation == SOURCE_BOUND_PHASING_OPERATION
                    && scheduled.tracked.contains(&ObjectReference::Live(object)))
        });
        if let Some((marker, _)) = held {
            if !markers.contains(&marker) {
                markers.push(marker);
            }
            continue;
        }
        for member in phased_out_with(state, object) {
            if returned.insert(member) {
                mutations.extend(phase_in_mutations(state, member, false)?);
            }
        }
    }
    mutations.extend(release_mutations(state, &markers)?);
    let query = super::query::RulesQuery::new(state, &engine.pack, &engine.characteristic_rules);
    super::phasing_prohibition::withhold_phase_ins(query, &mut mutations)?;
    Ok(mutations)
}

fn is_phased_out(state: &crate::state::MagicState, object: ObjectId) -> bool {
    state.active_object(object).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out),
    )
}

/// The permanent that the reference names, if it is phased out now. The
/// information of such a permanent is the record of when it phased out.
fn phased_out_object(
    state: &crate::state::MagicState,
    reference: &ObjectReference,
) -> Option<ObjectId> {
    let object = match reference {
        ObjectReference::Live(object) => *object,
        ObjectReference::LastKnown(known) => state.last_known.get(*known)?.object.id,
    };
    if !is_phased_out(state, object) {
        return None;
    }
    let live = ObjectReference::Live(object);
    (*reference == live
        || crate::state::object_information::for_reference(state, &live).as_ref()
            == Some(reference))
    .then_some(object)
}

/// When a permanent that is phased out now phased out. A game that began with
/// it phased out has no such record.
fn phased_out_at(
    state: &crate::state::MagicState,
    object: ObjectId,
) -> Option<crate::state::Timestamp> {
    state
        .active_object(object)?
        .designations
        .iter()
        .find(|value| value.kind == crate::state::object_information::LAST_AVAILABLE_INFORMATION)
        .map(|value| value.created_at)
}

/// A phased-out permanent and each attachment that phased out in the same
/// event.
fn phased_out_with(state: &crate::state::MagicState, object: ObjectId) -> Vec<ObjectId> {
    let out = phased_out_at(state, object);
    let mut group = vec![object];
    let mut cursor = 0;
    while let Some(host) = group.get(cursor).copied() {
        cursor += 1;
        for (_, relation) in state.relations().iter() {
            if relation.kind == RelationKind::Attachment
                && relation.to == RelationEndpoint::Object(host)
                && let RelationEndpoint::Object(attached) = relation.from
                && !group.contains(&attached)
                && is_phased_out(state, attached)
                && phased_out_at(state, attached) == out
            {
                group.push(attached);
            }
        }
    }
    group
}

pub(super) fn phase_in_mutations(
    state: &crate::state::MagicState,
    id: ObjectId,
    tapped: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let object = state
        .objects()
        .get(id)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let ObjectRole::Permanent(before) = &object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if !before.phased_out {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut after = before.clone();
    after.phased_out = false;
    after.tapped |= tapped;
    let retained = object
        .designations
        .iter()
        .filter(|value| {
            value.kind != crate::state::object_information::LAST_AVAILABLE_INFORMATION
                && value.kind != NEXT_TURN_PHASE_IN
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut mutations = Vec::new();
    if retained != object.designations {
        mutations.push(MagicEventKind::ObjectDesignationsChanged {
            object: id,
            before: object.designations.clone(),
            after: retained.into(),
        });
    }
    mutations.push(MagicEventKind::PermanentChanged {
        object: id,
        before: before.clone(),
        after,
        tapped_by: None,
    });
    Ok(mutations)
}
