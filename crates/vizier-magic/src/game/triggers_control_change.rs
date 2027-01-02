//! Delayed abilities that watch for their controller losing control of an object.
//!
//! The condition is a comparison, not an event, so the caller records the
//! watched controllers before it stages an event and compares them afterwards.

use std::collections::BTreeMap;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, TargetObjectDomain, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{EngineFault, ObservedTrigger};
use crate::game::control_continuity::Pending;
use crate::game::query::RulesQuery;
use crate::game::query_environment::RulesEnvironment;
use crate::state::{
    EffectId, EffectKind, EffectState, FlowAddress, GameInstanceStatus, MagicEventKind, MagicState,
    ObjectReference, ObjectRole, RulesSource, TypedValue, ZoneKind,
};

/// Only use the map for lookups. The effect traversal determines the order
/// of observations even when a single event changes many controllers.
#[derive(Debug, Clone, Default)]
pub(in crate::game) struct ControllerChangeSnapshot {
    entries: std::collections::HashMap<(FlowAddress, EffectId), PlayerId>,
    /// The permanents with a printed ability of a change of control, in the
    /// order of the battlefield.
    printed: Vec<(FlowAddress, PrintedWatcher)>,
    /// Who controlled each permanent, only beside a watcher that compares
    /// more than the loss of its own source.
    controllers: BTreeMap<FlowAddress, BTreeMap<ObjectId, PlayerId>>,
}

/// What a printed ability observes. Its scope is that of the player who gains
/// control, as its controller or an opponent of that player. The player who
/// had control before is the other side of the printed words.
enum Printed<'a> {
    /// "When you lose control of this": anyone else gains it.
    LosesSource,
    /// "When you gain control of this from another player."
    GainsSource,
    /// "Whenever an opponent gains control of a permanent from you."
    OpponentGains(&'a TargetPredicate),
}

impl<'a> Printed<'a> {
    fn of(ability: &'a AbilityDefinition) -> Result<Self, EngineFault> {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        let scope = trigger.controller_scope;
        match &trigger.object_filter {
            None if trigger.subject == TriggerSubject::Source
                && scope == TriggerControllerScope::Any =>
            {
                Ok(Self::LosesSource)
            }
            None if trigger.subject == TriggerSubject::Source
                && scope == TriggerControllerScope::SourceController =>
            {
                Ok(Self::GainsSource)
            }
            Some(filter)
                if trigger.subject == TriggerSubject::Any
                    && scope == TriggerControllerScope::OpponentOfSourceController =>
            {
                Ok(Self::OpponentGains(filter))
            }
            None | Some(_) => Err(EngineFault::TriggerConditionProgramUnhandled),
        }
    }
}

/// One permanent as it was before an event. The ability looks back in time
/// (rule 603.10d), so its abilities and its controller are these.
#[derive(Debug, Clone)]
struct PrintedWatcher {
    object: ObjectId,
    controller: PlayerId,
    abilities: Vec<AbilityDefId>,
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
    may_move_control: bool,
) -> Option<ControllerChangeSnapshot> {
    let mut snapshot = ControllerChangeSnapshot::default();
    // Every watcher is a retained delayed effect. No effects means no flow
    // traversal or characteristic query can contribute a snapshot entry.
    // A printed watcher needs no effect: a static ability can change who
    // controls its source. Most events cannot, and then no battlefield is read.
    let printed = may_move_control && queries.pack.watches_control_loss();
    if state.effects().is_empty() && !printed {
        return None;
    }
    let _: Result<(), EngineFault> = visit_running_flows(state, queries, |query| {
        for watcher in watchers(state, &query)? {
            let SubjectState::Controlled(controller) = watcher.subject else {
                continue;
            };
            snapshot
                .entries
                .insert((query.address(), watcher.id), controller);
        }
        if printed {
            let mut compares = false;
            for watcher in printed_watchers(&query)? {
                for ability in &watcher.abilities {
                    compares |= !matches!(
                        Printed::of(definition(&query, *ability)?)?,
                        Printed::LosesSource
                    );
                }
                snapshot.printed.push((query.address(), watcher));
            }
            if compares {
                snapshot
                    .controllers
                    .insert(query.address(), permanents(&query));
            }
        }
        Ok(())
    });
    // A watcher created by the event has no prior controller to compare.
    (!snapshot.entries.is_empty() || !snapshot.printed.is_empty()).then_some(snapshot)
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
        collect_printed(&query, snapshot, caused_by, output)?;
        for watcher in watchers(state, &query)? {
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

/// Whether a permanent on the battlefield would trigger as its controller
/// loses it.
pub(in crate::game) fn has_printed_watcher(query: &RulesQuery<'_>) -> Result<bool, EngineFault> {
    Ok(query.pack.watches_control_loss() && !printed_watchers(query)?.is_empty())
}

/// The permanents on the battlefield with a printed ability that triggers as
/// its controller loses it. A phased out permanent is not there (rule
/// 702.26b). The work is linear in the abilities of the battlefield.
fn printed_watchers(query: &RulesQuery<'_>) -> Result<Vec<PrintedWatcher>, EngineFault> {
    let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for source in query.battlefield_ability_sources(battlefield) {
        let SubjectState::Controlled(controller) = subject_state(query, *source) else {
            continue;
        };
        let abilities = crate::game::combat_trigger_definitions::definitions_with_query(
            *query,
            *source,
            TriggerEventKind::ControllerChanged,
        )?
        .into_iter()
        // A delayed ability of this event has no zone of its own.
        .filter(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.from_zone == Some(AbilityZone::Battlefield))
        })
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
        if !abilities.is_empty() {
            found.push(PrintedWatcher {
                object: *source,
                controller,
                abilities,
            });
        }
    }
    Ok(found)
}

/// The controller of each permanent that is not phased out.
fn permanents(query: &RulesQuery<'_>) -> BTreeMap<ObjectId, PlayerId> {
    query
        .optional_location(ZoneKind::Battlefield, None)
        .map(|battlefield| query.objects_in(battlefield))
        .unwrap_or_default()
        .iter()
        .filter_map(|object| {
            if let SubjectState::Controlled(controller) = subject_state(query, *object) {
                Some((*object, controller))
            } else {
                None
            }
        })
        .collect()
}

fn definition<'a>(
    query: &RulesQuery<'a>,
    ability: AbilityDefId,
) -> Result<&'a AbilityDefinition, EngineFault> {
    query
        .pack
        .catalog()
        .ability(ability)
        .ok_or(EngineFault::AbilityDefinition)
}

/// Queue the printed abilities that observe this change of control. A
/// departure is the other event of "when you lose control", which its own
/// observer reads. The work is linear in the watchers, and for each one that
/// describes permanents in the battlefield.
fn collect_printed(
    query: &RulesQuery<'_>,
    snapshot: &ControllerChangeSnapshot,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let none = BTreeMap::new();
    let before = snapshot.controllers.get(&query.address()).unwrap_or(&none);
    for (address, watcher) in &snapshot.printed {
        if *address != query.address() {
            continue;
        }
        let now = match subject_state(query, watcher.object) {
            SubjectState::Controlled(controller) => Some(controller),
            SubjectState::Phased | SubjectState::Departed => None,
        };
        // The watcher itself can leave in the same event, which its ability
        // still observes (rule 603.10d).
        let source = if query.object(watcher.object).is_some() {
            ObjectReference::Live(watcher.object)
        } else {
            ObjectReference::LastKnown(
                query
                    .latest_last_known(watcher.object)
                    .ok_or(EngineFault::Characteristics)?,
            )
        };
        for ability in &watcher.abilities {
            let ability = definition(query, *ability)?;
            let (times, controller) = match Printed::of(ability)? {
                Printed::LosesSource => (
                    usize::from(now.is_some_and(|now| now != watcher.controller)),
                    // The player who lost it controls the ability (603.3a).
                    watcher.controller,
                ),
                Printed::GainsSource => {
                    // This event does not look back: the ability belongs to
                    // the player who has the permanent now.
                    let Some(now) = now.filter(|now| {
                        *now != watcher.controller
                            && query
                                .current_characteristics(watcher.object)
                                .is_ok_and(|current| current.abilities.contains(&ability.id))
                    }) else {
                        continue;
                    };
                    (1, now)
                }
                Printed::OpponentGains(filter) => {
                    let lost = before.iter().filter(|(object, previous)| {
                        **previous == watcher.controller
                            && matches!(subject_state(query, **object),
                                SubjectState::Controlled(now)
                                    if query.players_are_opponents(watcher.controller, now))
                            && describes(query, (&source, watcher.controller), filter, **object)
                    });
                    (lost.count(), watcher.controller)
                }
            };
            for _ in 0..times {
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: source.clone(),
                    controller,
                    caused_by,
                    captured: Vec::new(),
                });
            }
        }
    }
    Ok(())
}

/// Whether the filter of the watcher describes the permanent.
fn describes(
    query: &RulesQuery<'_>,
    (source, controller): (&ObjectReference, PlayerId),
    filter: &TargetPredicate,
    object: ObjectId,
) -> bool {
    matches!(filter, TargetPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } if crate::game::query::bound_predicate_holds(
        *query,
        controller,
        Some(source),
        &ObjectReference::Live(object),
        (predicate, inputs),
        &[],
    ))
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

fn watchers<'a>(
    state: &MagicState,
    query: &RulesQuery<'a>,
) -> Result<Vec<Watcher<'a>>, EngineFault> {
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
    let mut watchers: Vec<_> = ids
        .into_iter()
        .filter_map(|id| watcher(query, id, query.effect(id)?))
        .collect();
    // A created ability that also observes another event of its source.
    for created in crate::game::created_watchers::watching(
        *query,
        vizier_content_magic::TriggerEventKind::ControllerChanged,
    )? {
        if !created.watches_source() {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        watchers.push(Watcher {
            id: created.effect,
            effect: created.state,
            ability: created.ability.id,
            subject: match created.source {
                ObjectReference::Live(object) => subject_state(query, *object),
                ObjectReference::LastKnown(_) => SubjectState::Departed,
            },
            watches_source: true,
        });
    }
    Ok(watchers)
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
