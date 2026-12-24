use std::collections::BTreeSet;

use vizier_core::{CheckedI64, ObjectId};

use super::command::{BoundaryPlan, faulted};
use super::effect_creation::locked_affected_set;
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ContinuousEffect, ContinuousLayer, DelayedTriggerEffect, Duration, EffectId, EffectKind,
    EffectKindId, EffectState, LayerPart, MagicEventKind, ObjectReference, ObjectRole, RuleTag,
    RulesSource, ScheduledEffect, SourceSnapshotPolicy, StackAbilityState, TargetRef, TypedValue,
    ZoneChangeRequest,
};
use vizier_content_magic::{BasicLandType, CounterKind};

pub(super) const MARKED_LAND_OPERATION: EffectKindId = EffectKindId(6);
pub(super) const MARKED_LAND_EVENT: RuleTag = RuleTag(122_002);
pub(super) const COUNTER_CLEANUP_UPKEEP: RuleTag = RuleTag(503_122);

pub(super) fn mark_mutations(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    counter_kind: CounterKind,
    land_type: BasicLandType,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let target = &crate::game::object_target(target)?;
    let counter_id = super::source_counter::kind_id(counter_kind);
    let Some(target_state) = engine.state.objects().get(*target) else {
        return Ok(Vec::new());
    };
    let before = target_state
        .counters
        .get(&counter_id)
        .copied()
        .unwrap_or(CheckedI64::ZERO);
    let after = before
        .checked_add(CheckedI64::new(1))
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let type_effect = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let mut mutations = vec![
        MagicEventKind::ObjectCounterChanged {
            object: *target,
            kind: counter_id,
            before,
            after,
            by: None,
        },
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: type_effect,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ability.source.clone()),
            controller: Some(ability.controller),
            created_at: engine.state.next_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(*target)),
            program: ability.program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(engine, *target),
                duration_conditions: vec![vizier_rules::DurationCondition::ObjectHasCounter {
                    object: vizier_rules::DurationObject::Affected,
                    counter: counter_kind,
                }],
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Type,
                    operation: super::command::basic_land_type_effect_operation(land_type),
                    capture_range: 0..1,
                    timestamp: engine.state.next_timestamp,
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(*target))],
        })),
    ];
    if !has_marker(engine, &ability.source, *target, counter_kind) {
        let marker = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id: marker,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ability.source.clone()),
            controller: Some(ability.controller),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: ability.program,
            kind: EffectKind::Scheduled(ScheduledEffect {
                operation: MARKED_LAND_OPERATION,
                event_kind: MARKED_LAND_EVENT,
                armed_at: engine.state.next_event,
                tracked: vec![ObjectReference::Live(*target)],
            }),
            captured: vec![TypedValue::Integer(CheckedI64::new(
                counter_kind.runtime_tag(),
            ))],
        })));
        // A placement can resolve after the source's departure trigger.
        // The marker persists for that incarnation, so a land already
        // cleaned by this source cannot rejoin the choice on a later mark.
        for (effect, registered) in engine.state.active_effects() {
            if cleanup_for(engine, registered, &ability.source, counter_kind) {
                let mut after = registered.clone();
                after
                    .captured
                    .push(TypedValue::Object(ObjectReference::Live(*target)));
                mutations.push(MagicEventKind::EffectChanged {
                    effect,
                    before: Box::new(registered.clone()),
                    after: Box::new(after),
                });
            }
        }
    }
    Ok(mutations)
}

fn has_marker(
    engine: &MagicEngine,
    source: &ObjectReference,
    target: ObjectId,
    counter: CounterKind,
) -> bool {
    engine.state.active_effects().any(|(_, effect)| {
        same_source(engine, &effect.source, source)
            && captured_counter(&effect.captured) == Some(counter)
            && matches!(
                &effect.kind,
                EffectKind::Scheduled(marker)
                    if marker.operation == MARKED_LAND_OPERATION
                        && marker.tracked == [ObjectReference::Live(target)]
            )
    })
}

fn cleanup_for(
    engine: &MagicEngine,
    effect: &EffectState,
    source: &ObjectReference,
    counter: CounterKind,
) -> bool {
    matches!(
        &effect.kind,
        EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: COUNTER_CLEANUP_UPKEEP,
            ..
        })
    ) && same_source(engine, &effect.source, source)
        && captured_counter(&effect.captured) == Some(counter)
}

pub(super) fn arm_mutations(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    counter_kind: CounterKind,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let source = RulesSource::Object(ability.source.clone());
    // A second registration shares this source's history of removals.
    // Keep the original placement markers separate from the remaining pool.
    let mut tracked = BTreeSet::new();
    for (_, effect) in engine.state.active_effects() {
        if cleanup_for(engine, effect, &ability.source, counter_kind) {
            tracked.clear();
            for value in &effect.captured {
                if let TypedValue::Object(reference) = value {
                    tracked.insert(reference.clone());
                }
            }
            break;
        }
        if same_source(engine, &effect.source, &ability.source)
            && captured_counter(&effect.captured) == Some(counter_kind)
            && let EffectKind::Scheduled(marker) = &effect.kind
            && marker.operation == MARKED_LAND_OPERATION
            && marker.event_kind == MARKED_LAND_EVENT
        {
            tracked.extend(marker.tracked.iter().cloned());
        }
    }
    let id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let mut captured = Vec::with_capacity(tracked.len() + 1);
    captured.push(TypedValue::Integer(CheckedI64::new(
        counter_kind.runtime_tag(),
    )));
    captured.extend(tracked.into_iter().map(TypedValue::Object));
    let mutations = vec![MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(ability.controller),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
        program: ability.program,
        kind: EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: COUNTER_CLEANUP_UPKEEP,
            ability: ability.definition,
            predicate: None,
            source_policy: SourceSnapshotPolicy::LastKnownAtTrigger,
            cancellation_cost: None,
        }),
        captured,
    }))];
    Ok(mutations)
}

fn captured_counter(values: &[TypedValue]) -> Option<CounterKind> {
    let TypedValue::Integer(value) = values.first()? else {
        return None;
    };
    CounterKind::from_runtime_tag(value.get())
}

fn same_source(
    engine: &MagicEngine,
    effect_source: &RulesSource,
    ability_source: &ObjectReference,
) -> bool {
    let RulesSource::Object(effect_source) = effect_source else {
        return false;
    };
    referenced_object(engine, effect_source)
        .is_some_and(|object| Some(object) == referenced_object(engine, ability_source))
}

fn referenced_object(engine: &MagicEngine, source: &ObjectReference) -> Option<ObjectId> {
    match source {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(last_known) => engine
            .state
            .last_known
            .get(*last_known)
            .map(|snapshot| snapshot.object.id),
    }
}

pub(super) fn cleanup_candidates(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<Vec<ObjectId>> {
    let (_, registration) = cleanup_effect(engine, ability)?;
    let land = engine.pack.catalog().registries.card_types.id_for("Land")?;
    let mut candidates = registration
        .captured
        .iter()
        .filter_map(|value| match value {
            TypedValue::Object(ObjectReference::Live(object))
                if engine
                    .state
                    .objects()
                    .get(*object)
                    .is_some_and(|state| matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out))
                    && engine.rules_query().current_characteristics_shared(*object)
                        .is_ok_and(|current| current.type_line.card_types.contains(&land)) =>
            {
                Some(*object)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    Some(candidates)
}

pub(super) fn current_cleanup_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let ability = engine
        .state
        .objects()
        .get(stack_object)
        .and_then(|object| {
            let ObjectRole::StackAbility(ability) = &object.role else {
                return None;
            };
            Some(ability)
        })?;
    cleanup_candidates(engine, ability)
}

pub(super) fn finish_suspended_cleanup(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: ObjectId,
) -> MagicOutcome {
    let Some(ability) = engine.state.objects().get(stack_object).and_then(|object| {
        let ObjectRole::StackAbility(ability) = &object.role else {
            return None;
        };
        Some(ability.clone())
    }) else {
        return faulted(EngineFault::StackObject);
    };
    finish_cleanup(engine, meta, stack_object, &ability, Some(chosen))
}

fn cleanup_effect(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<(EffectId, EffectState)> {
    let counter = captured_counter(&ability.captured)?;
    engine.state.active_effects().find_map(|(id, effect)| {
        (same_source(engine, &effect.source, &ability.source)
            && captured_counter(&effect.captured) == Some(counter)
            && effect.controller == Some(ability.controller)
            && matches!(
                &effect.kind,
                EffectKind::DelayedTrigger(DelayedTriggerEffect {
                    event_kind: COUNTER_CLEANUP_UPKEEP,
                    ability: definition,
                    ..
                }) if *definition == ability.definition
            ))
        .then(|| (id, effect.clone()))
    })
}

pub(super) fn finish_cleanup(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    chosen: Option<ObjectId>,
) -> MagicOutcome {
    let Some((_, before_effect)) = cleanup_effect(engine, ability) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(counter_kind) = captured_counter(&before_effect.captured) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let counter_id = super::source_counter::kind_id(counter_kind);
    let mut mutations = vec![start_resolving(engine, stack_object)];
    if let Some(chosen) = chosen {
        let candidates = cleanup_candidates(engine, ability).unwrap_or_default();
        if !candidates.contains(&chosen) {
            return faulted(EngineFault::ProgramEvaluation);
        }
        if let Some(state) = engine.state.objects().get(chosen) {
            let before = state
                .counters
                .get(&counter_id)
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            if before != CheckedI64::ZERO {
                mutations.push(MagicEventKind::ObjectCounterChanged {
                    object: chosen,
                    kind: counter_id,
                    before,
                    after: CheckedI64::ZERO,
                    by: None,
                });
            }
        }
        // Only a real removal makes this land ineligible at later upkeeps.
        if mutations.iter().any(|event| matches!(event, MagicEventKind::ObjectCounterChanged { object, .. } if *object == chosen)) {
            for (effect,before) in engine.state.active_effects() {
                if cleanup_for(engine,before,&ability.source,counter_kind) {
                    let mut after = before.clone();
                    after.captured.retain(|value| value != &TypedValue::Object(ObjectReference::Live(chosen)));
                    mutations.push(MagicEventKind::EffectChanged {
                        effect,before: Box::new(before.clone()),after:Box::new(after),
                    });
                }
            }
        }
    }
    let requests = vec![ZoneChangeRequest::retire(stack_object)];
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ability.source.clone()),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: mutations,
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![requests],
            post_zone_change_library_edits: Vec::new(),
            after: vec![stop_resolving(engine, stack_object)],
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}
