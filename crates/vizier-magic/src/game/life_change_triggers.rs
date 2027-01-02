//! Observe committed gains and losses for life-change triggers. The scope of
//! each trigger names the players it watches.
//!
//! CR 118.3: damage dealt to a player and a paid or lost life total both cause
//! that player to lose life. Applying damage lowers the life total inside its
//! own event, so the boundary reports the loss from the damage assignments,
//! while every other life change arrives as a `LifeChanged` event.

use vizier_content_magic::{
    SourceTapCondition, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};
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
    collect_change(
        query,
        player,
        TriggerEventKind::LifeChange,
        lost,
        caused_by,
        output,
    )
}

/// One observation per gain event, regardless of the number of life gained.
pub(super) fn collect_gain(
    query: RulesQuery<'_>,
    player: PlayerId,
    gained: GameInt,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    if gained <= GameInt::ZERO || query.player(player).is_none() {
        return Ok(());
    }
    collect_change(
        query,
        player,
        TriggerEventKind::LifeGain,
        gained,
        caused_by,
        output,
    )
}

fn collect_change(
    query: RulesQuery<'_>,
    player: PlayerId,
    event: TriggerEventKind,
    amount: GameInt,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in super::combat_trigger_definitions::current_instances(
            query,
            *source,
            event,
            &current.abilities,
        )? {
            if !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            {
                continue;
            }
            observe(
                query,
                (ability, &ObjectReference::Live(*source), controller),
                (player, event, amount, caused_by),
                output,
            )?;
        }
    }
    for emblem in super::emblem_watchers::watching(query, event)? {
        observe(
            query,
            (
                emblem.ability,
                &ObjectReference::Live(emblem.object),
                emblem.controller,
            ),
            (player, event, amount, caused_by),
            output,
        )?;
    }
    for created in super::created_watchers::watching(query, event)? {
        let first = output.len();
        observe(
            query,
            (created.ability, created.source, created.controller),
            (player, event, amount, caused_by),
            output,
        )?;
        super::created_watchers::give_kept(&created.state.captured, &mut output[first..]);
    }
    for watcher in super::graveyard_watchers::watching(query, event)? {
        observe(
            query,
            (watcher.ability, &watcher.source, watcher.controller),
            (player, event, amount, caused_by),
            output,
        )?;
    }
    Ok(())
}

/// Whether the spell or ability that resolves now, and so causes the change,
/// is one that the observer describes (rule 603.2). A cost or a turn-based
/// action has no such cause.
fn caused(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    source: &ObjectReference,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    let Some(resolving) = query.active_flow().stack.resolving.as_ref() else {
        return Ok(false);
    };
    let Some(by) = super::counter_actor::resolving_controller(query) else {
        return Ok(false);
    };
    super::ward_triggers::stack_cause_fits(query, (resolving, by), (source, controller), ability)
}

/// Observe one change of a life total for one ability of one source.
fn observe(
    query: RulesQuery<'_>,
    (ability, source, controller): (
        &vizier_content_magic::AbilityDefinition,
        &ObjectReference,
        PlayerId,
    ),
    (player, event, amount, caused_by): (PlayerId, TriggerEventKind, GameInt, EventSeq),
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    let player_watched = match trigger.controller_scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => controller == player,
        TriggerControllerScope::OpponentOfSourceController => {
            query.players_are_opponents(controller, player)
        }
        TriggerControllerScope::ChosenPlayer | TriggerControllerScope::AttachedController => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    if !player_watched {
        return Ok(());
    }
    // The boundary tests an event condition and an intervening "if" of each
    // observed trigger (rules 603.2 and 603.4).
    if !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != vizier_content_magic::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != vizier_content_magic::TriggerActivationKindFilter::Any
        || trigger.exclude_source
        || trigger.object_filter.is_some()
        || !matches!(
            (trigger.subject, &trigger.observation_condition),
            (
                TriggerSubject::Any,
                None | Some(TriggerObservationCondition::StackCause { .. })
            ) | (
                TriggerSubject::SimultaneousMatching,
                Some(TriggerObservationCondition::LifeLostExactly(_))
            )
        )
    {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    if let Some(TriggerObservationCondition::LifeLostExactly(exactly)) =
        trigger.observation_condition
    {
        // The damage of one event reports a loss for each player, and one
        // trigger stands for all of them (rule 603.2c).
        if amount.get() != i64::from(exactly)
            || output.iter().any(|seen| {
                seen.caused_by == caused_by
                    && seen.address == query.address()
                    && seen.ability.id == ability.id
                    && seen.source == *source
            })
        {
            return Ok(());
        }
    } else if trigger.observation_condition.is_some()
        && !caused(query, ability, source, controller)?
    {
        return Ok(());
    }
    let mut captured = match (event, trigger.captures.as_slice()) {
        (TriggerEventKind::LifeGain | TriggerEventKind::LifeChange, []) => Vec::new(),
        (TriggerEventKind::LifeGain, [TriggerCapture::LifeGained])
        | (TriggerEventKind::LifeChange, [TriggerCapture::LifeLost]) => {
            vec![TypedValue::Integer(amount)]
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    super::trigger_event_values::add_event_player(
        query.pack.catalog(),
        ability,
        event,
        Some(player),
        &mut captured,
    )?;
    // A payment with the validated LifeLost capture repeats once per point.
    if ability.resolution_payment.is_some()
        && event == TriggerEventKind::LifeChange
        && amount.get() > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    output.push(ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: source.clone(),
        controller,
        caused_by,
        captured,
    });
    Ok(())
}

#[cfg(test)]
#[path = "life_gain_trigger_tests.rs"]
pub(super) mod gain_tests;
