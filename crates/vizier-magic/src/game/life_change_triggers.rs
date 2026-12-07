//! Observe committed gains and losses for controller life-change triggers.
//!
//! CR 118.3: damage dealt to a player and a paid or lost life total both cause
//! that player to lose life. Applying damage lowers the life total inside its
//! own event, so the boundary reports the loss from the damage assignments,
//! while every other life change arrives as a `LifeChanged` event.

use vizier_content_magic::{SourceTapCondition, TriggerControllerScope, TriggerSubject};
use vizier_core::{EventSeq, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{GameInt, ObjectReference, ObjectRole, TypedValue, ZoneKind};

/// A life-loss event raises one trigger and captures the amount lost. A typed
/// resolution contract decides whether that amount repeats any instruction.
pub(super) fn collect(
    query: RulesQuery<'_>,
    player: PlayerId,
    lost: GameInt,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    if lost <= GameInt::ZERO || query.player(player).is_none() {
        return Ok(());
    }
    collect_change(query, player, Some(lost), caused_by, output)
}

/// One observation per gain event, regardless of the number of life gained.
pub(super) fn collect_gain(
    query: RulesQuery<'_>,
    player: PlayerId,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    collect_change(query, player, None, caused_by, output)
}

fn collect_change(
    query: RulesQuery<'_>,
    player: PlayerId,
    lost: Option<GameInt>,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let event = if lost.is_some() {
        vizier_content_magic::TriggerEventKind::LifeChange
    } else {
        vizier_content_magic::TriggerEventKind::LifeGain
    };
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.objects_in(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let Some(definition) = super::trigger_reference::card_definition(object) else {
            continue;
        };
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        if controller != player {
            continue;
        }
        for ability in query.pack.life_change_trigger_definitions(definition) {
            if !current.abilities.contains(&ability.id) {
                continue;
            }
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            if !trigger.observes(event) {
                continue;
            }
            if !trigger.additional_events.is_empty()
                || trigger.condition_program.is_some()
                || trigger.intervening_condition.is_some()
                || trigger.step.is_some()
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || trigger.source_tap_condition != SourceTapCondition::Any
                || trigger.activation_cost_filter
                    != vizier_content_magic::TriggerActivationCostFilter::Any
                || trigger.activation_kind_filter
                    != vizier_content_magic::TriggerActivationKindFilter::Any
                || trigger.controller_scope != TriggerControllerScope::SourceController
                || trigger.exclude_source
                || trigger.subject != TriggerSubject::Any
                || trigger.object_filter.is_some()
                || if lost.is_some() {
                    trigger.captures.as_slice() != [vizier_content_magic::TriggerCapture::LifeLost]
                } else {
                    !trigger.captures.is_empty()
                }
                || trigger.observation_condition.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            // A payment with the validated LifeLost capture repeats once per point.
            if ability.resolution_payment.is_some()
                && lost.is_some_and(|amount| {
                    amount.get() > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                })
            {
                return Err(EngineFault::ProgramEvaluation);
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*source),
                controller,
                caused_by,
                captured: lost.map(TypedValue::Integer).into_iter().collect(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "life_gain_trigger_tests.rs"]
pub(super) mod gain_tests;
