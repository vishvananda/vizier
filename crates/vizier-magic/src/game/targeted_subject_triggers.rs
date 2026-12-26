//! Targeting observations whose subject differs from the observing permanent.
use super::{
    CommittedEvent, EngineFault, ObjectId, ObjectReference, ObservedTrigger, RulesQuery, TypedValue,
};
use crate::game::described_subjects::Watcher;
use crate::state::{ObjectRole, TargetRef, ZoneKind};
use vizier_content_magic::{
    SourceTapCondition, TriggerCapture, TriggerControllerScope, TriggerDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_core::PlayerId;

pub(super) fn collect(
    query: RulesQuery<'_>,
    observed: &super::TargetingObservation,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for &source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !query.object(source).is_some_and(
            |object| matches!(&object.role, ObjectRole::Permanent(status) if !status.phased_out),
        ) {
            continue;
        }
        let current = query
            .current_characteristics(source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in query
            .ability_instances(source, &current.abilities, |ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == TriggerEventKind::BecomesTarget
                        && matches!(
                            trigger.subject,
                            TriggerSubject::Any | TriggerSubject::TargetedPlayer
                        )
                })
            })
            .map_err(|_| EngineFault::Characteristics)?
        {
            let Some(trigger) = &ability.trigger else {
                continue;
            };
            let of_players = trigger.subject == TriggerSubject::TargetedPlayer;
            if trigger.source_tap_condition != SourceTapCondition::Any
                || !of_players && trigger.controller_scope != TriggerControllerScope::Any
                || trigger.condition_program.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            if !super::describes_cause(query, observed, source, controller, ability)? {
                continue;
            }
            if of_players {
                players(
                    query,
                    observed,
                    (source, controller),
                    ability,
                    event,
                    output,
                )?;
                continue;
            }
            let condition = trigger.observation_condition.as_ref();
            let missed = |target| {
                super::super::targeting_history::was_targeted_before(query, target, condition)
            };
            // A described subject reads the shared predicate with the
            // source's inputs, once for each targeted permanent.
            if let Some(watcher) = Watcher::of(query, source, controller, ability) {
                let permanents: Vec<ObjectId> = observed
                    .targets
                    .iter()
                    .copied()
                    .filter(|&target| {
                        !missed(target) && query.object(target).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(status) if !status.phased_out))
                    })
                    .collect();
                let observed_before = output.len();
                watcher.observe(&permanents, event.sequence, output);
                for found in &mut output[observed_before..] {
                    if stores_stack_object(trigger) {
                        found.captured =
                            vec![TypedValue::Object(ObjectReference::Live(observed.stack))];
                    }
                    add_player(query, ability, observed.controller, &mut found.captured)?;
                }
                continue;
            }
            for &target in &observed.targets {
                if trigger.exclude_source && source == target || missed(target) {
                    continue;
                }
                if !query.object(target).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(status) if !status.phased_out)) {continue;}
                if trigger
                    .object_filter
                    .as_ref()
                    .is_some_and(|filter| !match filter {
                        vizier_content_magic::TargetPredicate::PermanentCharacteristics {
                            ..
                        } => crate::game::query::permanent_characteristics_match(
                            query,
                            target,
                            filter,
                            Some(controller),
                            Some(&ObjectReference::Live(source)),
                        ),
                        // A description with inputs reads them from the
                        // observing permanent: "another permanent you
                        // control".
                        vizier_content_magic::TargetPredicate::ObjectMatching {
                            predicate,
                            inputs,
                            ..
                        } => crate::game::query::bound_predicate_holds(
                            query,
                            controller,
                            Some(&ObjectReference::Live(source)),
                            &ObjectReference::Live(target),
                            (predicate, inputs.as_slice()),
                            &crate::game::text_words::ability_substitutions(
                                query,
                                &ObjectReference::Live(source),
                                ability.id,
                            ),
                        ),
                        _ => crate::game::query::predicate_matches(
                            query,
                            filter,
                            controller,
                            None,
                            &TargetRef::Object(target),
                        ),
                    })
                {
                    continue;
                }
                let named = named_object(trigger, observed, target);
                let mut captured = vec![TypedValue::Object(ObjectReference::Live(named))];
                add_player(query, ability, observed.controller, &mut captured)?;
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(source),
                    controller,
                    caused_by: event.sequence,
                    captured,
                });
            }
        }
    }
    Ok(())
}

/// One trigger for each targeted player that the controller scope of the
/// observer admits (rule 603.2). Work: one pass over the targeted players.
fn players(
    query: RulesQuery<'_>,
    observed: &super::TargetingObservation,
    (source, controller): (ObjectId, PlayerId),
    ability: &vizier_content_magic::AbilityDefinition,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(trigger) = &ability.trigger else {
        return Ok(());
    };
    for &player in &observed.players {
        let admitted = match trigger.controller_scope {
            TriggerControllerScope::Any => true,
            TriggerControllerScope::SourceController => player == controller,
            TriggerControllerScope::OpponentOfSourceController => {
                query.players_are_opponents(controller, player)
            }
            TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
        };
        if !admitted {
            continue;
        }
        let mut captured = if stores_stack_object(trigger) {
            vec![TypedValue::Object(ObjectReference::Live(observed.stack))]
        } else {
            Vec::new()
        };
        add_player(query, ability, observed.controller, &mut captured)?;
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by: event.sequence,
            captured,
        });
    }
    Ok(())
}

/// Whether the ability reads the spell or ability that chose the target.
fn stores_stack_object(trigger: &TriggerDefinition) -> bool {
    trigger
        .captures
        .contains(&TriggerCapture::ActivatedStackAbility)
}

/// The object that the observation stores: the spell or ability that chose
/// the target, for an ability that reads it, else `permanent`.
pub(super) fn named_object(
    trigger: &TriggerDefinition,
    observed: &super::TargetingObservation,
    permanent: ObjectId,
) -> ObjectId {
    if stores_stack_object(trigger) {
        observed.stack
    } else {
        permanent
    }
}

/// The controller of the spell or ability that chose the target, for an
/// ability that names that player.
pub(super) fn add_player(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    player: vizier_core::PlayerId,
    captured: &mut Vec<TypedValue>,
) -> Result<(), EngineFault> {
    crate::game::trigger_event_values::add_event_player(
        query.pack.catalog(),
        ability,
        TriggerEventKind::BecomesTarget,
        Some(player),
        captured,
    )
}
