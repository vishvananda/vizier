//! Magic's per-turn trigger limits belong to each source and active grant, not its definition alone.
use super::EngineFault;
use crate::game::{query::RulesQuery, query_environment::RulesEnvironment};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    MagicState, ObjectReference, RulesSource, Timestamp, TurnIdRef, TypedValue,
};
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityTrait, TriggerObservationCondition,
};
use vizier_core::ObjectId;

pub(in crate::game) const MARKER: DesignationKindId = DesignationKindId(603_002);

pub(super) fn uses_limit(ability: &AbilityDefinition) -> bool {
    ability.traits.contains(&AbilityTrait::TriggerOnceEachTurn)
        || ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observation_condition == Some(TriggerObservationCondition::OnlyOnceEachTurn)
        })
}

pub(crate) fn observes_death(ability: &AbilityDefinition) -> bool {
    ability.traits.contains(&AbilityTrait::TriggerOnceEachTurn)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger
                .event
                .observes_battlefield_death(trigger.from_zone, trigger.to_zone)
        })
}

pub(super) type AbilityOrigin = (ObjectId, Option<Timestamp>);

pub(super) fn unused_origins(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<AbilityOrigin>, EngineFault> {
    let object = query.object(source).ok_or(EngineFault::AbilityDefinition)?;
    let mut origins = ability_origins(query, source, ability)?;
    origins.retain(|&(origin, epoch)| {
        !object
            .designations
            .iter()
            .any(|record| matches_instance(query, record, ability, origin, epoch))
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

pub(super) fn spend(
    query: RulesQuery<'_>,
    source: ObjectId,
    ability: AbilityDefId,
    origins: impl IntoIterator<Item = AbilityOrigin>,
    events: &mut Vec<MagicEventKind>,
) -> Result<usize, EngineFault> {
    let object = query.object(source).ok_or(EngineFault::AbilityDefinition)?;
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
        let current = updated.as_ref().map_or(before, |(after, _)| after);
        if current
            .iter()
            .any(|record| matches_instance(query, record, ability, origin, epoch))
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
            (before.clone(), next)
        });
        *next = next.checked_add(1).ok_or(EngineFault::EffectIdentity)?;
        after.push(DesignationState {
            id: DesignationOccurrenceId(*next),
            kind: MARKER,
            slot: 0,
            value: TypedValue::AbilityDefinition(ability),
            source: RulesSource::Object(ObjectReference::Live(origin)),
            created_at: query.next_timestamp(),
            duration: Duration::UntilEndOfTurn(TurnIdRef {
                game: query.address().game,
                flow: query.address().flow,
                turn: query.active_flow().turn.turn,
            }),
        });
        count += 1;
    }
    if let Some((after, _)) = updated {
        events.push(MagicEventKind::ObjectDesignationsChanged {
            object: source,
            before: before.clone(),
            after,
        });
    }
    Ok(count)
}

fn matches_instance(
    query: RulesQuery<'_>,
    record: &DesignationState,
    ability: AbilityDefId,
    origin: ObjectId,
    epoch: Option<Timestamp>,
) -> bool {
    record.kind == MARKER
        && record.slot == 0
        && record.value == TypedValue::AbilityDefinition(ability)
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
    for (source, object) in state.objects().iter() {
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
                query
                    .ability_origins(source, ability)
                    .map_err(|_| EngineFault::Characteristics)?
                    .into_iter()
                    .any(|(origin, epoch)| matches_instance(query, record, ability, origin, epoch))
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
                after,
            });
        }
    }
    Ok(events)
}
