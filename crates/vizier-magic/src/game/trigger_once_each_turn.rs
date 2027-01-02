//! Magic's trigger limits belong to each source and active grant, not its
//! definition alone. One mark on the source is one use: it lasts until the end
//! of the turn, or for a limit of the object's whole life as long as the
//! object.
use super::EngineFault;
use crate::game::triggers::ObservedTrigger;
use crate::game::{query::RulesQuery, query_environment::RulesEnvironment};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, LastKnownId,
    MagicEventKind, MagicState, ObjectReference, RulesSource, Timestamp, TurnIdRef, TypedValue,
};
use std::collections::BTreeMap;
pub(super) use vizier_content_magic::observes_departure;
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, TriggerEventKind, TriggerObservationCondition,
    TriggerUseLimit,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) const MARKER: DesignationKindId = DesignationKindId(603_002);

/// One use each turn: the limit of an action that an ability takes once.
const ONCE_EACH_TURN: TriggerUseLimit = TriggerUseLimit {
    uses: 1,
    each_turn: true,
};

fn limit(ability: &AbilityDefinition) -> Option<TriggerUseLimit> {
    vizier_content_magic::trigger_use_limit(ability).or_else(|| {
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| {
                trigger.observation_condition == Some(TriggerObservationCondition::OnlyOnceEachTurn)
            })
            .then_some(ONCE_EACH_TURN)
    })
}

/// The ability whose mark counts the uses of `ability`. The events of one
/// line share its limit. An action that a line takes once has no limit, and
/// its events share the mark in the same way (rule 603.2h).
fn mark_key(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: AbilityDefId,
) -> AbilityDefId {
    line_key(catalog, ability, |definition| Some(limit(definition)))
}

/// The ability that holds the marks of a printed line. A line that names
/// several events is one definition for each event, all with its ordinal, and
/// they share what `shared` reads of them: the first holds the marks. An
/// ability without it holds its own. The definitions are adjacent, so the
/// work is linear in the events of one line.
pub(super) fn line_key<T: PartialEq>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: AbilityDefId,
    shared: impl Fn(&AbilityDefinition) -> Option<T>,
) -> AbilityDefId {
    let Some(definition) = catalog.ability(ability) else {
        return ability;
    };
    let Some(wanted) = shared(definition) else {
        return ability;
    };
    let mut key = ability;
    for index in (0..ability.index()).rev() {
        let Some(earlier) = catalog.ability(AbilityDefId::from_index(index)) else {
            break;
        };
        if earlier.owner != definition.owner
            || earlier.ordinal != definition.ordinal
            || shared(earlier).as_ref() != Some(&wanted)
        {
            break;
        }
        key = earlier.id;
    }
    key
}

pub(super) fn uses_limit(ability: &AbilityDefinition) -> bool {
    limit(ability).is_some()
}

/// Whether a source that left the battlefield had already used its limit.
/// Its last known information holds the uses (rule 603.10a).
pub(super) fn spent_before_departure(
    query: RulesQuery<'_>,
    source: LastKnownId,
    ability: &AbilityDefinition,
) -> bool {
    let key = mark_key(query.pack.catalog(), ability.id);
    limit(ability).is_some_and(|limit| {
        query.last_known(source).is_some_and(|known| {
            known
                .object
                .designations
                .iter()
                .filter(|record| {
                    record.kind == MARKER
                        && record.value == TypedValue::AbilityDefinition(key)
                        && query.duration_active(&record.duration)
                })
                .count()
                >= limit.uses as usize
        })
    })
}

/// The slot of the mark that says who took an action. A trigger limit counts
/// for every controller and has slot zero.
fn actor_slot(player: PlayerId) -> u16 {
    u16::try_from(player.0).map_or(u16::MAX, |seat| seat.saturating_add(1))
}

/// Whether `player` already took with this source the action that `ability`
/// limits to once each turn (rule 603.2h). Another player who controls the
/// source later has not taken it. Such an ability has no trigger limit, so
/// only its own action writes this mark. A source that left keeps its marks in
/// its last known information.
pub(super) fn action_taken(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    player: PlayerId,
    ability: AbilityDefId,
) -> bool {
    let ability = mark_key(query.pack.catalog(), ability);
    query.reference_object(source).is_some_and(|object| {
        object.designations.iter().any(|record| {
            record.kind == MARKER
                && record.slot == actor_slot(player)
                && record.value == TypedValue::AbilityDefinition(ability)
                && query.duration_active(&record.duration)
        })
    })
}

/// Whether the ability's program records that it took its once-each-turn
/// action, so its mark is not a trigger limit.
pub(super) fn marks_action(pack: &crate::CardPack, ability: AbilityDefId) -> bool {
    pack.catalog()
        .ability(ability)
        .and_then(|definition| definition.programs.resolution)
        .and_then(|program| pack.verified_program(program))
        .is_some_and(|(program, _)| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::TakeAbilityAction,
                ))
        })
}

/// Record that `player` took the action with this source, for each instance of
/// the ability that it has. A source that left is a new object later and keeps no mark.
pub(super) fn take_action(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    player: PlayerId,
    ability: AbilityDefId,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let &ObjectReference::Live(source) = source else {
        return Ok(());
    };
    if query.object(source).is_none() {
        return Ok(());
    }
    let mut origins = ability_origins(query, source, ability)?;
    if origins.is_empty() {
        origins.push((source, None));
    }
    spend_in_slot(query, source, ability, origins, actor_slot(player), events)?;
    Ok(())
}

pub(super) type AbilityOrigin = (ObjectId, Option<Timestamp>);

pub(super) fn unused_origins(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<AbilityOrigin>, EngineFault> {
    let object = query.object(source).ok_or(EngineFault::AbilityDefinition)?;
    let uses = limit_of(query, ability).uses as usize;
    let mut origins = ability_origins(query, source, ability)?;
    origins.retain(|&(origin, epoch)| {
        object
            .designations
            .iter()
            .filter(|record| matches_instance(query, record, ability, (origin, epoch), 0))
            .count()
            < uses
    });
    origins.sort_unstable();
    origins.dedup();
    Ok(origins)
}

pub(super) fn ability_origins(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<AbilityOrigin>, EngineFault> {
    query
        .ability_origins(source, ability)
        .map_err(|_| EngineFault::Characteristics)
}

/// An event condition is part of the event, so an event that it does not
/// hold for spends no use (rules 603.2 and 603.2h). A limited ability whose
/// observer records the use as it collects has a condition that reads no
/// value of the event, so this answers before the observer makes one.
pub(super) fn event_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    ability: &AbilityDefinition,
) -> Result<bool, EngineFault> {
    if !uses_limit(ability) {
        return Ok(true);
    }
    super::trigger_condition::event::holds_at(query, (source, controller), ability, &[])
}

pub(super) fn admit(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: &AbilityDefinition,
    events: &mut Vec<MagicEventKind>,
) -> Result<usize, EngineFault> {
    if !uses_limit(ability) {
        return Ok(1);
    }
    spend(
        query,
        source,
        ability.id,
        ability_origins(query, source, ability.id)?,
        events,
    )
}

/// Whether the queue, not the observer, admits the triggers of this ability.
fn queued_limit(ability: &AbilityDefinition) -> Option<TriggerUseLimit> {
    vizier_content_magic::trigger_use_limit(ability).filter(|_| {
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event.queues_limit(&trigger.additional_events))
    })
}

/// Whether the observer, not the queue, records the uses of this ability.
pub(super) fn spends_as_observed(ability: &AbilityDefinition) -> bool {
    uses_limit(ability) && queued_limit(ability).is_none()
}

/// Whether the ability triggers once for the members of one group, and the
/// tokens or cards of one change can enter as several events (rule 603.2c).
/// A use that the first event records would hide the later members, so the
/// queue admits the one trigger after it took them.
pub(super) fn admits_group_when_queued(ability: &AbilityDefinition) -> bool {
    uses_limit(ability)
        && super::event_members::keeps(ability)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.to_zone == Some(AbilityZone::Battlefield)
        })
}

/// Admits the queuing triggers of the events whose observers record no use. A
/// trigger whose condition is false spends nothing (rule 603.4). Returns the
/// marks to write before the triggers queue. The work is linear in the
/// triggers.
pub(in crate::game) fn admit_queued(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    triggers: &mut Vec<ObservedTrigger>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut marks = Vec::new();
    append_queued_marks(state, queries, triggers, &mut marks)?;
    Ok(marks)
}

/// Attack eligibility and a trigger limit can mark the same permanent.
/// Spend each use against the latest designation in this transaction.
pub(in crate::game) fn append_queued_marks(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    triggers: &mut Vec<ObservedTrigger>,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let queued = |ability: &AbilityDefinition| {
        queued_limit(ability)
            .or_else(|| admits_group_when_queued(ability).then(|| limit(ability))?)
    };
    if !triggers
        .iter()
        .any(|observed| queued(&observed.ability).is_some())
    {
        return Ok(());
    }
    let mut live = BTreeMap::new();
    let mut departed = BTreeMap::new();
    for observed in std::mem::take(triggers) {
        let Some(limit) = queued(&observed.ability) else {
            triggers.push(observed);
            continue;
        };
        let query = queries
            .for_flow(state, observed.address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if !super::trigger_condition::boundary_holds_with_captures(
            query,
            &observed.source,
            observed.controller,
            &observed.ability,
            &observed.captured,
        )? || !super::trigger_condition::event::holds_in(query, &observed)?
        {
            continue;
        }
        // A source can leave before its trigger queues.
        let (present, last_known) = match observed.source {
            ObjectReference::Live(source) if query.object(source).is_some() => (Some(source), None),
            ObjectReference::Live(source) => (None, query.latest_last_known(source)),
            ObjectReference::LastKnown(source) => (None, Some(source)),
        };
        // One use for each grant of the ability, whatever the event made.
        let key = mark_key(query.pack.catalog(), observed.ability.id);
        let left = if let Some(source) = present {
            let left = live.entry((source, key)).or_insert(0);
            // Spend the next use of each grant only when a trigger needs it.
            if *left == 0 {
                *left = admit(query, source, &observed.ability, events)?;
            }
            left
        } else {
            if last_known
                .is_some_and(|known| spent_before_departure(query, known, &observed.ability))
            {
                continue;
            }
            departed
                .entry((last_known, key))
                .or_insert(limit.uses as usize)
        };
        if *left > 0 {
            *left -= 1;
            triggers.push(observed);
        }
    }
    Ok(())
}

pub(super) fn spend(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
    origins: impl IntoIterator<Item = AbilityOrigin>,
    events: &mut Vec<MagicEventKind>,
) -> Result<usize, EngineFault> {
    spend_in_slot(query, source, ability, origins, 0, events)
}

fn spend_in_slot(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
    origins: impl IntoIterator<Item = AbilityOrigin>,
    slot: u16,
    events: &mut Vec<MagicEventKind>,
) -> Result<usize, EngineFault> {
    let object = query.object(source).ok_or(EngineFault::AbilityDefinition)?;
    let limit = limit_of(query, ability);
    let before = events
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectDesignationsChanged { object, after, .. }
                if *object == source =>
            {
                Some(after)
            }
            _ => None,
        })
        .unwrap_or(&object.designations);
    let mut updated: Option<(Vec<DesignationState>, u64)> = None;
    let mut count = 0;
    for (origin, epoch) in origins {
        let current: &[DesignationState] = updated
            .as_ref()
            .map_or(before.as_slice(), |(after, _)| after.as_slice());
        if current
            .iter()
            .filter(|record| matches_instance(query, record, ability, (origin, epoch), slot))
            .count()
            >= limit.uses as usize
        {
            continue;
        }
        let (after, next) = updated.get_or_insert_with(|| {
            let next = before
                .iter()
                .map(|value| value.id.0)
                .max()
                .unwrap_or(0)
                .max(query.next_transaction().0);
            (before.to_vec(), next)
        });
        *next = next.checked_add(1).ok_or(EngineFault::EffectIdentity)?;
        let duration = if limit.each_turn {
            Duration::UntilEndOfTurn(TurnIdRef {
                game: query.address().game,
                flow: query.address().flow,
                turn: query.active_flow().turn.turn,
            })
        } else {
            Duration::Permanent
        };
        after.push(DesignationState {
            id: DesignationOccurrenceId(*next),
            kind: MARKER,
            slot,
            value: TypedValue::AbilityDefinition(mark_key(query.pack.catalog(), ability)),
            source: RulesSource::Object(ObjectReference::Live(origin)),
            created_at: query.next_timestamp(),
            duration,
        });
        count += 1;
    }
    if let Some((after, _)) = updated {
        events.push(MagicEventKind::ObjectDesignationsChanged {
            object: source,
            before: before.clone(),
            after: after.into(),
        });
    }
    Ok(count)
}

/// The limit of a marked ability. An ability with no trigger limit marks its
/// once-each-turn action.
fn limit_of(query: RulesQuery<'_>, ability: AbilityDefId) -> TriggerUseLimit {
    query
        .pack
        .catalog()
        .ability(ability)
        .and_then(limit)
        .unwrap_or(ONCE_EACH_TURN)
}

fn matches_instance(
    query: RulesQuery<'_>,
    record: &DesignationState,
    ability: AbilityDefId,
    (origin, epoch): AbilityOrigin,
    slot: u16,
) -> bool {
    record.kind == MARKER
        && record.slot == slot
        && record.value == TypedValue::AbilityDefinition(mark_key(query.pack.catalog(), ability))
        && record.source == RulesSource::Object(ObjectReference::Live(origin))
        && epoch.is_none_or(|epoch| record.created_at >= epoch)
        && query.duration_active(&record.duration)
}

/// Forget a removed instance before a later grant of the same definition can trigger again.
pub(in crate::game) fn expired(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = Vec::new();
    let marked = state.objects_with_designations();
    #[cfg(test)]
    debug_assert_eq!(
        marked,
        state
            .objects()
            .iter()
            .filter_map(|(id, object)| (!object.designations.is_empty()).then_some(id))
            .collect::<Vec<_>>()
    );
    for source in marked {
        let object = state.objects().get(source).expect("indexed live object");
        if !object
            .designations
            .iter()
            .any(|record| record.kind == MARKER)
        {
            continue;
        }
        let Some(context) = state.active_or_enclosing_flow(object.game) else {
            continue;
        };
        let query = queries
            .for_flow(state, context.address())
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let mut after = Vec::new();
        for record in &object.designations {
            let retain = if record.kind == MARKER {
                let TypedValue::AbilityDefinition(ability) = record.value else {
                    return Err(EngineFault::AbilityDefinition);
                };
                on_own_face(query, source, record, ability)
                    || query
                        .ability_origins(source, ability)
                        .map_err(|_| EngineFault::Characteristics)?
                        .into_iter()
                        .any(|(origin, epoch)| {
                            matches_instance(query, record, ability, (origin, epoch), record.slot)
                        })
            } else {
                true
            };
            if retain {
                after.push(record.clone());
            }
        }
        if after != object.designations {
            events.push(MagicEventKind::ObjectDesignationsChanged {
                object: source,
                before: object.designations.clone(),
                after: after.into(),
            });
        }
    }
    Ok(events)
}

/// Whether the mark is for an ability that the object's own card prints on one
/// of its faces. A permanent that transforms or converts is the same object
/// (rule 712.18), so the use stays while the other face is up.
fn on_own_face(
    query: RulesQuery<'_>,
    source: ObjectId,
    record: &DesignationState,
    ability: AbilityDefId,
) -> bool {
    let catalog = query.pack.catalog();
    record.source == RulesSource::Object(ObjectReference::Live(source))
        && query
            .object(source)
            .and_then(|object| object.representation.card_like())
            .and_then(crate::state::CardLikeRepresentation::card_definition)
            .and_then(|id| catalog.card(id))
            .is_some_and(|card| {
                card.faces
                    .iter()
                    .filter_map(|face| catalog.face(*face))
                    .any(|face| face.abilities.contains(&ability))
            })
}
