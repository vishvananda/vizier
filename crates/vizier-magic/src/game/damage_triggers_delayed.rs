//! Repeated damage watchers keep the watched incarnation and original controller.
//! A created damage watcher observes as a printed one does (rule 603.7).
use super::{DamageEvent, EngineFault, EventSeq, ObservedTrigger, RulesQuery, TypedValue};
use crate::state::{DelayedTriggerEffect, EffectKind, EffectState, RulesSource};
use vizier_content_magic::{TriggerEventKind, TriggerSubject};

pub(super) fn collect(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    excess: &std::collections::BTreeMap<vizier_core::ObjectId, i64>,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        let created = delayed.event_kind == super::super::schedule::CREATED_WATCH_SCHEDULE;
        if !created && delayed.event_kind != super::super::schedule::CATALOG_DAMAGE_SCHEDULE
            || effect
                .flow
                .is_some_and(|flow| flow != query.active_flow_id())
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        if created {
            created_watch(
                query,
                (damage, excess, caused_by),
                (effect, delayed),
                output,
            )?;
            continue;
        }
        let [TypedValue::Object(watched)] = effect.captured.as_slice() else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let ability = query
            .pack
            .catalog()
            .ability(delayed.ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        if !vizier_content_magic::delayed_damage_life_gain::is_linked_payload(
            query.pack.catalog(),
            ability,
        ) {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        let total = damage
            .assignments
            .iter()
            .filter(|assignment| assignment.source == *watched)
            .try_fold(crate::state::GameInt::ZERO, |total, assignment| {
                total
                    .checked_add(super::assignment_total(query, assignment)?)
                    .map_err(|_| EngineFault::ProgramEvaluation)
            })?;
        if total <= crate::state::GameInt::ZERO {
            continue;
        }
        let controller = effect.controller.ok_or(EngineFault::TriggerPlayer)?;
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by,
            captured: vec![TypedValue::Player(controller), TypedValue::Integer(total)],
        });
    }
    Ok(())
}

/// Puts the triggers of one created watcher for one damage event on `output`.
/// Zone changes and casts offer a watcher of another event.
fn created_watch(
    query: RulesQuery<'_>,
    (damage, excess, caused_by): (
        &DamageEvent,
        &std::collections::BTreeMap<vizier_core::ObjectId, i64>,
        EventSeq,
    ),
    (effect, delayed): (&EffectState, &DelayedTriggerEffect),
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let ability = query
        .pack
        .catalog()
        .ability(delayed.ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::AbilityDefinition)?;
    if trigger.event != TriggerEventKind::Damage {
        return Ok(());
    }
    let controller = effect.controller.ok_or(EngineFault::TriggerPlayer)?;
    let RulesSource::Object(source) = &effect.source else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    let recorded = match super::super::created_watchers::split_kept(&effect.captured).0 {
        [] => None,
        [TypedValue::Object(object)] => Some(object),
        [_, ..] => return Err(EngineFault::UnsupportedTriggerEffect),
    };
    let first = output.len();
    if let TriggerSubject::MatchingDamage(watch) = trigger.subject {
        let watcher = super::subject_dispatch::matching::Watcher {
            source: source.clone(),
            controller,
            ability,
            recorded,
        };
        super::subject_dispatch::matching::observe(
            query,
            (damage, excess, caused_by),
            watcher,
            watch,
            output,
        )?;
    } else if trigger.subject == TriggerSubject::ControlledCreatureCombatDamage
        && recorded.is_none()
    {
        super::super::controlled_combat_player_hits::creature_hits(
            query,
            (damage, caused_by),
            (source.clone(), controller, ability),
            None,
            output,
        )?;
    } else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    }
    super::super::created_watchers::give_kept(&effect.captured, &mut output[first..]);
    Ok(())
}
