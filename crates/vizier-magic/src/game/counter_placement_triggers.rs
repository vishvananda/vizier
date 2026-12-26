//! "Whenever one or more counters are put on ..." and "are removed from ..."
//! (rules 122.6 and 603.2c). A permanent gets counters when a committed change
//! raises a count, or when it enters with them, and loses them when a change
//! lowers a count.
//!
//! Work for each committed event: one classification of the event, then one
//! pass over the battlefield's abilities only when the pack has a watcher and
//! the event changed counters. Each watcher is tested against each permanent
//! whose counters changed.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, AbilityZone, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};

use std::collections::BTreeMap;

use super::EngineFault;
use super::described_subjects::Watcher;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::CardPack;
use crate::state::{
    CommittedEvent, CounterKindId, DAMAGE_COUNTERS, DEFENSE_COUNTER, DamageEvent, DamageRecipient,
    GameInt, LOYALTY_COUNTER, MagicEventKind, MagicState, ObjectReference, ObjectRole, ObjectState,
    RulesSource, TypedValue,
};
use vizier_core::EventSeq;

/// Counters of one kind that one object got or lost.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub(super) object: ObjectId,
    pub(super) kind: CounterKindId,
    pub(super) count: i64,
    pub(super) removed: bool,
    /// The object's counters of this kind after the placement.
    total: i64,
    /// The player who puts them. `None` for counters that an object enters
    /// with, which its controller puts (rule 122.6a).
    pub(super) by: Option<PlayerId>,
}

fn entry_counters(object: &ObjectState) -> impl Iterator<Item = Placement> + '_ {
    object
        .counters
        .iter()
        .map(|(kind, count)| Placement {
            object: object.id,
            kind: *kind,
            count: count.get(),
            removed: false,
            total: count.get(),
            by: None,
        })
        .filter(|placement| placement.count > 0)
}

/// Every change of a count is read here. Only a permanent is kept later, so
/// an object that arrives in another zone gives nothing.
/// Damage names no player and no total: `query` reads them. A reader of the
/// objects and kinds alone gives none.
pub(super) fn placements(query: Option<RulesQuery<'_>>, kind: &MagicEventKind) -> Vec<Placement> {
    if let MagicEventKind::DamageDealt(damage) = kind {
        return damage_counters(query, damage);
    }
    if let MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before,
        after,
        by,
    } = kind
    {
        if after.get() != before.get() {
            let removed = after.get() < before.get();
            return vec![Placement {
                object: *object,
                kind: *kind,
                count: after
                    .get()
                    .abs_diff(before.get())
                    .try_into()
                    .unwrap_or(i64::MAX),
                removed,
                total: after.get(),
                by: *by,
            }];
        }
        return Vec::new();
    }
    if let MagicEventKind::ObjectCreated { object, .. } = kind {
        return entry_counters(object).collect();
    }
    if let MagicEventKind::ZoneChanged(batch) = kind {
        return batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .flat_map(|successor| entry_counters(&successor.object))
            .collect();
    }
    Vec::new()
}

/// The -1/-1 counters of wither and infect damage, which the controller of
/// the source puts (rules 120.3d, 702.80a and 702.90c): one placement for
/// each creature and player. Work: one pass of the recipients, each with a
/// search of the placements by key.
fn damage_counters(query: Option<RulesQuery<'_>>, damage: &DamageEvent) -> Vec<Placement> {
    let kind = super::counter_kind::MINUS_ONE_MINUS_ONE_COUNTER;
    let mut placements: BTreeMap<(ObjectId, Option<PlayerId>), Placement> = BTreeMap::new();
    for assignment in &damage.assignments {
        let Some(infect) = &assignment.infect else {
            continue;
        };
        let by = query.and_then(|query| {
            super::counted_replacement::source_controller(query, &assignment.source)
        });
        for recipient in &assignment.recipients {
            let DamageRecipient::Object { object, amount } = *recipient else {
                continue;
            };
            let count = infect
                .counted_creatures
                .binary_search_by_key(&object, |(object, _)| *object)
                .map_or(amount, |at| infect.counted_creatures[at].1)
                .get();
            if count <= 0
                || infect.creatures.binary_search(&object).is_err()
                || infect.spared_creatures.contains(&object)
            {
                continue;
            }
            placements
                .entry((object, by))
                .and_modify(|kept| kept.count = kept.count.saturating_add(count))
                .or_insert_with(|| Placement {
                    object,
                    kind,
                    count,
                    removed: false,
                    total: query
                        .and_then(|query| query.object(object))
                        .and_then(|object| object.counters.get(&kind))
                        .map_or(0, |total| total.get()),
                    by,
                });
        }
    }
    placements.into_values().collect()
}

/// The loyalty and defense counters that damage is about to remove (rules
/// 120.3c and 120.3h), read before the damage: no later state keeps the number
/// that a permanent held. The damage removes no more than that number. Work:
/// one pass of the recipients and one read of each damaged permanent.
pub(super) fn removed_by_damage(query: RulesQuery<'_>, damage: &DamageEvent) -> Vec<Placement> {
    if !query.pack.watches_counter_placement() {
        return Vec::new();
    }
    let mut dealt: BTreeMap<(ObjectId, CounterKindId), i64> = BTreeMap::new();
    for assignment in &damage.assignments {
        for recipient in &assignment.recipients {
            let DamageRecipient::Object { object, amount } = *recipient else {
                continue;
            };
            let spared = assignment
                .infect
                .as_ref()
                .is_some_and(|infect| infect.spared_creatures.contains(&object));
            if amount.get() <= 0 || spared {
                continue;
            }
            // What a permanent that is no planeswalker or battle keeps.
            let exceptions = &assignment.exceptions;
            for kind in DAMAGE_COUNTERS {
                let kept = (kind == LOYALTY_COUNTER
                    && exceptions.keeps_loyalty.binary_search(&object).is_ok())
                    || (kind == DEFENSE_COUNTER
                        && exceptions.keeps_defense.binary_search(&object).is_ok());
                if kept {
                    continue;
                }
                let total = dealt.entry((object, kind)).or_default();
                *total = total.saturating_add(amount.get());
            }
        }
    }
    dealt
        .into_iter()
        .filter_map(|((object, kind), amount)| {
            let held = query.object(object)?.counters.get(&kind)?.get();
            let count = amount.min(held);
            (count > 0).then(|| Placement {
                object,
                kind,
                count,
                removed: true,
                total: held - count,
                by: None,
            })
        })
        .collect()
}

/// Whether the player of a placement stands in this relation to the watcher's
/// controller. That player is the recorded one, or for an entry the
/// controller of the permanent (rule 122.6a).
fn put_by(
    query: RulesQuery<'_>,
    scope: TriggerControllerScope,
    controller: PlayerId,
    placement: &Placement,
) -> bool {
    let by = placement.by.or_else(|| {
        query
            .current_characteristics_shared(placement.object)
            .ok()
            .and_then(|current| current.controller)
    });
    by.is_some_and(|by| super::counter_actor::stands(query, scope, controller, by))
}

/// The number of counters of the change, for an ability that reads it
/// ("that many").
pub(super) fn amount_input(
    pack: &CardPack,
    ability: &AbilityDefinition,
    count: i64,
) -> Option<TypedValue> {
    super::damage_triggers::captures_event_amount(pack.catalog(), ability)
        .then(|| TypedValue::Integer(GameInt::new(count)))
}

/// The counter of a watched change, whether the ability triggers for each
/// counter, and whether the change removes them.
fn watched_change(event: TriggerEventKind) -> Option<(Option<CounterKindId>, bool, bool)> {
    if event == TriggerEventKind::AnyCountersPlaced {
        return Some((None, false, false));
    }
    if event == TriggerEventKind::AnyCountersRemoved {
        return Some((None, false, true));
    }
    let (counter, each, removed) = if let TriggerEventKind::CountersPlaced(counter) = event {
        (counter, false, false)
    } else if let TriggerEventKind::CounterPlaced(counter) = event {
        (counter, true, false)
    } else if let TriggerEventKind::CountersRemoved(counter) = event {
        (counter, false, true)
    } else if let TriggerEventKind::CounterRemoved(counter) = event {
        (counter, true, true)
    } else {
        return None;
    };
    Some((Some(super::source_counter::kind_id(counter)), each, removed))
}

/// The placements of one event as one for each object and direction, with the
/// counters of every kind summed. Work: the placements squared, and one
/// permanent gets few kinds.
fn every_kind(placements: &[Placement]) -> Vec<Placement> {
    let mut merged: Vec<Placement> = Vec::new();
    for placement in placements {
        match merged
            .iter_mut()
            .find(|kept| kept.object == placement.object && kept.removed == placement.removed)
        {
            Some(kept) => kept.count = kept.count.saturating_add(placement.count),
            None => merged.push(*placement),
        }
    }
    merged
}

/// Appends the triggers for the counters that damage removed, which the event
/// does not show.
pub(super) fn collect_damage_removals(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    pack: &CardPack,
    caused_by: EventSeq,
    removals: &[Placement],
    output: &mut Vec<ObservedTrigger>,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if removals.is_empty() {
        return Ok(());
    }
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let placements = removals.to_vec();
    watch((query, pack, caused_by), placements, output, writes)
}

/// Appends the observed triggers. `writes` receives the once-each-turn marks.
pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    pack: &CardPack,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    // A position setup puts no counter.
    if !pack.watches_counter_placement()
        || event.provenance.source == RulesSource::Rule(super::puzzle::SETUP_RULE)
    {
        return Ok(());
    }
    // The event that ends a subgame leaves no active flow, and it puts no
    // counter.
    let listed = placements(None, &event.kind);
    if listed.is_empty() {
        return Ok(());
    }
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    // Damage names no player and no total: the query reads them.
    let placements = if let MagicEventKind::DamageDealt(_) = &event.kind {
        placements(Some(query), &event.kind)
    } else {
        listed
    };
    watch((query, pack, event.sequence), placements, output, writes)
}

fn watch(
    (query, pack, caused_by): (RulesQuery<'_>, &CardPack, EventSeq),
    mut placements: Vec<Placement>,
    output: &mut Vec<ObservedTrigger>,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    placements.retain(|placement| {
        query.object(placement.object).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
    });
    if placements.is_empty() {
        return Ok(());
    }
    let battlefield = query.location(crate::state::ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let abilities = query
            .ability_instances(*source, &current.abilities, |ability| {
                ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.watches_counters())
                    && ability
                        .active_zones
                        .zones
                        .contains(&AbilityZone::Battlefield)
            })
            .map_err(|_| EngineFault::Characteristics)?;
        if abilities.is_empty() {
            continue;
        }
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in abilities {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            // The filter above admits only the four events.
            let Some((watched, each, removed)) = watched_change(trigger.event) else {
                continue;
            };
            let described = Watcher::of(query, *source, controller, ability);
            // "One or more counters are put on one or more ...": one trigger
            // for the change, whatever number of permanents it describes.
            let group = Watcher::of_group(query, *source, controller, ability);
            // "When the fourth counter is put": only the placement that
            // brings the total there.
            let threshold = if let Some(TriggerObservationCondition::CounterTotalReaches(total)) =
                trigger.observation_condition
            {
                Some(i64::from(total))
            } else {
                None
            };
            let first = trigger.observation_condition
                == Some(TriggerObservationCondition::FirstForObjectThisTurn);
            let putter = if let Some(TriggerObservationCondition::CountersBy(scope)) =
                trigger.observation_condition
            {
                Some(scope)
            } else {
                None
            };
            // "One or more counters" counts every kind of one object as
            // one placement.
            let merged;
            let candidates = if watched.is_some() {
                &placements
            } else {
                merged = every_kind(&placements);
                &merged
            };
            for placement in candidates.iter().filter(|placement| {
                watched.is_none_or(|watched| placement.kind == watched)
                    && placement.removed == removed
                    && putter.is_none_or(|scope| put_by(query, scope, controller, placement))
                    && !(first && super::happenings::had_counters(query, placement.object, watched))
                    && threshold.is_none_or(|total| {
                        placement.total - placement.count < total && total <= placement.total
                    })
            }) {
                let subject = if let Some(watcher) = &group {
                    if !watcher.describes(placement.object) {
                        continue;
                    }
                    None
                } else if let Some(watcher) = &described {
                    if !watcher.describes(placement.object) {
                        continue;
                    }
                    Some(placement.object)
                } else if trigger.subject == TriggerSubject::Source && placement.object == *source {
                    None
                } else {
                    continue;
                };
                // "One counter" and a group of permanents have no one count.
                let amount = (!each && group.is_none())
                    .then(|| amount_input(pack, ability, placement.count))
                    .flatten();
                for _ in 0..if each { placement.count } else { 1 } {
                    for _ in
                        0..super::trigger_once_each_turn::admit(query, *source, ability, writes)?
                    {
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: subject
                                .map(|object| TypedValue::Object(ObjectReference::Live(object)))
                                .into_iter()
                                .chain(amount.clone())
                                .collect(),
                        });
                    }
                }
                if group.is_some() {
                    break;
                }
            }
        }
    }
    Ok(())
}
