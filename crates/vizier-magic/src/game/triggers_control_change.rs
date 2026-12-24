//! Delayed abilities that watch for their controller losing control of an object.
//!
//! The condition is a comparison, not an event, so the caller records the
//! watched controllers before it stages an event and compares them afterwards.

use vizier_content_magic::AbilityDefId;
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{EngineFault, ObservedTrigger};
use crate::game::control_continuity::Pending;
use crate::game::query::RulesQuery;
use crate::game::query_environment::RulesEnvironment;
use crate::state::{
    EffectId, EffectKind, EffectState, FlowAddress, GameInstanceStatus, MagicEventKind, MagicState,
    ObjectReference, ObjectRole, RulesSource, TypedValue,
};

/// Only use the map for lookups. The effect traversal determines the order
/// of observations even when a single event changes many controllers.
#[derive(Debug, Clone, Default)]
pub(in crate::game) struct ControllerChangeSnapshot {
    entries: std::collections::HashMap<(FlowAddress, EffectId), PlayerId>,
}

/// A live delayed ability watching one permanent's controller.
struct Watcher<'a> {
    id: EffectId,
    effect: &'a EffectState,
    ability: AbilityDefId,
    subject: SubjectState,
    /// Whether the ability watches its own source, as "when you lose control
    /// of this creature" does, instead of the object it captured last.
    watches_source: bool,
}

/// What the watched permanent is now, which decides whether its controller can
/// be compared at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectState {
    /// On the battlefield under this player's control.
    Controlled(PlayerId),
    /// Phased out, which is not a control change, so the watcher waits.
    Phased,
    /// No longer a permanent, so nothing it watches can be tapped again.
    Departed,
}

pub(in crate::game) fn snapshot_controller_changes(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Option<ControllerChangeSnapshot> {
    let mut snapshot = ControllerChangeSnapshot::default();
    // Every watcher is a retained delayed effect. No effects means no flow
    // traversal or characteristic query can contribute a snapshot entry.
    if state.effects().is_empty() {
        return None;
    }
    let _: Result<(), EngineFault> = visit_running_flows(state, queries, |query| {
        for watcher in watchers(state, &query) {
            let SubjectState::Controlled(controller) = watcher.subject else {
                continue;
            };
            snapshot
                .entries
                .insert((query.address(), watcher.id), controller);
        }
        Ok(())
    });
    // A watcher created by the event has no prior controller to compare.
    (!snapshot.entries.is_empty()).then_some(snapshot)
}

/// Queue every watcher whose controller lost the permanent. Retire it
/// exactly once, staging the removal at the end of a prepared group or
/// returning it directly outside one.
///
/// Departure also ends control (603.10d). The ability still goes on the stack
/// even if the captured incarnation is no longer on the battlefield when the
/// ability tries to affect it. A watcher whose controller did not control the
/// departing object is retired without triggering.
pub(in crate::game) fn collect_controller_change_triggers(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    snapshot: &ControllerChangeSnapshot,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    mut pending: Option<&mut Pending>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    visit_running_flows(state, queries, |query| {
        for watcher in watchers(state, &query) {
            let Some(&previous) = snapshot.entries.get(&(query.address(), watcher.id)) else {
                continue;
            };
            let controller = watcher
                .effect
                .controller
                .ok_or(EngineFault::UnsupportedTriggerEffect)?;
            match watcher.subject {
                SubjectState::Phased => continue,
                SubjectState::Controlled(current)
                    if previous != controller || current == previous =>
                {
                    continue;
                }
                SubjectState::Departed | SubjectState::Controlled(_) => {}
            }
            if let Some(group) = pending.as_deref_mut() {
                if !group.retire(watcher.id) {
                    continue;
                }
            } else {
                removals.push(MagicEventKind::EffectRemoved {
                    effect: watcher.id,
                    before: Box::new(watcher.effect.clone()),
                });
            }
            if previous != controller {
                continue;
            }
            let RulesSource::Object(source) = &watcher.effect.source else {
                return Err(EngineFault::UnsupportedTriggerEffect);
            };
            let ability = query
                .pack
                .catalog()
                .ability(watcher.ability)
                .ok_or(EngineFault::AbilityDefinition)?;
            // A watcher of its own source keeps every capture for its payload;
            // any other watcher's last capture is only the object it watched.
            let captured = &watcher.effect.captured;
            let payload = if watcher.watches_source {
                captured.as_slice()
            } else {
                &captured[..captured.len() - 1]
            };
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: source.clone(),
                controller,
                caused_by,
                captured: payload.to_vec(),
            });
        }
        Ok(())
    })?;
    Ok(removals)
}

/// Walks the active flow and its ancestors, which share this permanent's rules.
fn visit_running_flows(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    mut visit: impl FnMut(RulesQuery<'_>) -> Result<(), EngineFault>,
) -> Result<(), EngineFault> {
    let mut address = state.active_flow_address();
    while let Ok(context) = state.flow_context(address) {
        if matches!(context.instance().status, GameInstanceStatus::Running)
            && let Ok(query) = queries.for_flow(state, address)
        {
            visit(query)?;
        }
        let Some(parent) = &context.instance().parent else {
            break;
        };
        address = FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(())
}

fn watchers<'a>(state: &MagicState, query: &RulesQuery<'a>) -> Vec<Watcher<'a>> {
    let ids = state.delayed_trigger_candidates(
        query.address().game,
        crate::game::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE,
    );
    if crate::state::verifying_memos() {
        let reference: Vec<_> = query
            .effects()
            .filter_map(|(id, effect)| {
                matches!(&effect.kind, EffectKind::DelayedTrigger(trigger)
                if trigger.event_kind == crate::game::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE)
                .then_some(id)
            })
            .collect();
        assert_eq!(ids, reference, "controller change subscriptions");
    }
    ids.into_iter()
        .filter_map(|id| watcher(query, id, query.effect(id)?))
        .collect()
}

fn watcher<'a>(
    query: &RulesQuery<'a>,
    id: EffectId,
    effect: &'a EffectState,
) -> Option<Watcher<'a>> {
    if effect.flow.is_some_and(|flow| flow != query.address().flow)
        || !query.duration_active(&effect.duration)
    {
        return None;
    }
    let EffectKind::DelayedTrigger(trigger) = &effect.kind else {
        return None;
    };
    if trigger.event_kind != crate::game::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE {
        return None;
    }
    let watches_source = query
        .pack
        .catalog()
        .ability(trigger.ability)
        .and_then(|ability| ability.trigger.as_ref())
        .is_some_and(|watched| watched.subject == vizier_content_magic::TriggerSubject::Source);
    let watched = if watches_source {
        match &effect.source {
            RulesSource::Object(source) => Some(source),
            _ => return None,
        }
    } else {
        match effect.captured.last() {
            Some(TypedValue::Object(object)) => Some(object),
            _ => return None,
        }
    };
    // A departing permanent rewrites its reference to the last known
    // incarnation, which is already proof that the battlefield no longer holds it.
    let subject = match watched {
        Some(ObjectReference::Live(object)) => subject_state(query, *object),
        Some(ObjectReference::LastKnown(_)) => SubjectState::Departed,
        None => return None,
    };
    Some(Watcher {
        id,
        effect,
        ability: trigger.ability,
        subject,
        watches_source,
    })
}

/// Phasing out is not a control change, so a phased-out permanent keeps its
/// watcher waiting rather than reading that absence as a loss of control.
fn subject_state(query: &RulesQuery<'_>, object: ObjectId) -> SubjectState {
    let Some(state) = query.object(object) else {
        return SubjectState::Departed;
    };
    let ObjectRole::Permanent(permanent) = &state.role else {
        return SubjectState::Departed;
    };
    if permanent.phased_out {
        return SubjectState::Phased;
    }
    query
        .current_characteristics(object)
        .ok()
        .and_then(|value| value.controller)
        .map_or(SubjectState::Departed, SubjectState::Controlled)
}
