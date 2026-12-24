//! Preserve one delayed registration's own turn start and declared attackers.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefId, AbilityLinkRole, AbilityZone, DefinitionCatalog, ProgramId,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{
    DelayedTriggerEffect, EffectKind, MagicEventKind, ObjectReference, ObjectRole,
    SourceSnapshotPolicy, Timestamp, TypedValue, ZoneKind,
};

pub(in crate::game) fn is_ability(catalog: &DefinitionCatalog, id: AbilityDefId) -> bool {
    let Some(ability) = catalog.ability(id) else {
        return false;
    };
    ability.active_zones.zones == [AbilityZone::Battlefield]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::End)
                && trigger.subject == TriggerSubject::Any
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.captures.is_empty()
                && trigger.additional_events.is_empty()
        })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(vizier_content_magic::registered_turn_nonattacker_destruction)
}

pub(in crate::game) fn disclosable<O: Ord, C>(
    catalog: &DefinitionCatalog,
    producer: ProgramId,
    delayed: &DelayedTriggerEffect,
    captures: &[TypedValue<O, C>],
) -> bool {
    delayed.event_kind == super::NEXT_END_STEP_SCHEDULE
        && delayed.source_policy == SourceSnapshotPolicy::LastKnownAtTrigger
        && delayed.cancellation_cost.is_none()
        && delayed.predicate.is_none()
        && catalog
            .linked_ability_with_role(delayed.ability, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|source| {
                source.programs.resolution == Some(producer)
                    && catalog.linked_ability_pair(source.id) == Some(delayed.ability)
            })
        && valid_captures(captures)
}

pub(in crate::game) fn valid_captures<O: Ord, C>(values: &[TypedValue<O, C>]) -> bool {
    let [
        TypedValue::Player(_),
        TypedValue::Integer(start),
        attackers @ ..,
    ] = values
    else {
        return false;
    };
    if start.get() < 0 || values.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return false;
    }
    let mut seen = BTreeSet::new();
    attackers
        .iter()
        .all(|value| matches!(value, TypedValue::Object(attacker) if seen.insert(attacker)))
}

pub(super) fn capture_start(
    query: RulesQuery<'_>,
    values: &mut Vec<TypedValue>,
) -> Result<(), EngineFault> {
    if !matches!(values.as_slice(), [TypedValue::Player(player)] if Some(*player) == query.active_player())
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    values.push(
        timestamp_value(query.active_flow().turn.started_at)
            .ok_or(EngineFault::InvalidResolutionEffect)?,
    );
    let turn = query.active_flow().turn.turn;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    values.extend(query.objects_in(battlefield).iter().filter_map(|id| {
        let row = query.object(*id)?;
        matches!(&row.role, ObjectRole::Permanent(permanent)
            if permanent.last_declared_attacker_turn == Some(turn))
        .then_some(TypedValue::Object(ObjectReference::Live(*id)))
    }));
    if values.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(())
}

pub(in crate::game) fn timestamp_value<O, C>(timestamp: Timestamp) -> Option<TypedValue<O, C>> {
    Some(TypedValue::Integer(i64::try_from(timestamp.0).ok()?.into()))
}

pub(in crate::game) fn captured_timestamp<O, C>(values: &[TypedValue<O, C>]) -> Option<Timestamp> {
    let TypedValue::Integer(value) = values.get(1)? else {
        return None;
    };
    Some(Timestamp(u64::try_from(value.get()).ok()?))
}

pub(in crate::game) fn record_attackers(
    query: RulesQuery<'_>,
    player: PlayerId,
    attackers: &[ObjectId],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if attackers.is_empty() {
        return Ok(());
    }
    let turn_start = query.active_flow().turn.started_at;
    for (id, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if effect.flow != Some(query.address().flow)
            || delayed.event_kind != super::NEXT_END_STEP_SCHEDULE
            || !matches!(effect.captured.first(), Some(TypedValue::Player(registered)) if *registered == player)
            || captured_timestamp(&effect.captured) != Some(turn_start)
            || !is_ability(query.pack.catalog(), delayed.ability)
        {
            continue;
        }
        if !disclosable(
            query.pack.catalog(),
            effect.program,
            delayed,
            &effect.captured,
        ) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let mut captured = effect.captured.clone();
        captured
            .retain(|value| !matches!(value, TypedValue::Object(ObjectReference::LastKnown(_))));
        let seen = captured
            .iter()
            .filter_map(|value| {
                if let TypedValue::Object(ObjectReference::Live(attacker)) = value {
                    Some(*attacker)
                } else {
                    None
                }
            })
            .collect::<BTreeSet<_>>();
        captured.extend(
            attackers
                .iter()
                .filter(|attacker| !seen.contains(attacker))
                .map(|attacker| TypedValue::Object(ObjectReference::Live(*attacker))),
        );
        if captured.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        if captured != effect.captured {
            let mut after = effect.clone();
            after.captured = captured;
            mutations.push(MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(effect.clone()),
                after: Box::new(after),
            });
        }
    }
    Ok(())
}
