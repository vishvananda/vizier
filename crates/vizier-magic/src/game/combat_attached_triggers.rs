//! Combat-block observations for abilities on permanents attached to a combatant.

use vizier_content_magic::{
    AbilityKind, AbilityTrait, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId};

use super::query::predicate_matches;
use super::triggers::ObservedTrigger;
use super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, TargetRef, TypedValue};

/// Observes a combat relation for triggered abilities on Auras attached to the
/// combatant. The combatant is the trigger subject; the other member of the
/// relation is captured for the delayed resolution.
pub(super) fn observe_pair(
    engine: &MagicEngine,
    combatant: ObjectId,
    other: ObjectId,
    observation: super::combat_pair_triggers::CombatPairObservation,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let other_controller = query
        .current_characteristics(other)
        .map_err(|_| EngineFault::Characteristics)?
        .controller;

    for aura in query.attachments(combatant) {
        let current = query
            .current_characteristics(aura)
            .map_err(|_| EngineFault::Characteristics)?;
        let aura_controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        let abilities = query
            .ability_instances(aura, &current.abilities, |ability| {
                ability.kind == AbilityKind::Triggered
                    && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(TriggerEventKind::CombatBlock)
                            || trigger.observes(TriggerEventKind::CreatureBlocks)
                    })
                    && ability.programs.resolution.is_some()
            })
            .map_err(|_| EngineFault::Characteristics)?;
        for ability in abilities {
            let Some(trigger) = ability.trigger.as_ref() else {
                return Err(EngineFault::ZoneTriggerMissingMetadata);
            };
            // Entering already blocking does not make the blocker "block".
            // The attacker does become blocked by that new creature.
            if observation.origin == crate::state::BlockOrigin::PutBlocking
                && observation.role == TriggerSubject::CombatBlocker
            {
                continue;
            }
            if !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
                || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
                || trigger.condition_program.is_some()
                // "Becomes blocked by" observes only the pair in which the
                // attached creature is the attacker (rule 509.3d).
                || !(trigger.subject == TriggerSubject::AttachedObject
                    || (trigger.subject == TriggerSubject::AttachedAttacker
                        && observation.role == TriggerSubject::CombatAttacker))
                || trigger.exclude_source
                || !trigger.object_filter.as_ref().is_none_or(|predicate| {
                    predicate_matches(
                        query,
                        predicate,
                        aura_controller,
                        None,
                        &TargetRef::Object(other),
                    )
                })
                || !controller_matches(
                    query,
                    trigger.controller_scope,
                    aura_controller,
                    other_controller,
                )
            {
                continue;
            }
            // "Blocks" observes only the pair in which the attached
            // creature is the blocker (rule 509.3a).
            if !trigger.observes(TriggerEventKind::CombatBlock)
                && observation.role != TriggerSubject::CombatBlocker
            {
                continue;
            }
            let mut captured = super::combat_pair_triggers::pair_values(
                trigger,
                combatant,
                other,
                observation.role,
            );
            if vizier_content_magic::combat_destruction_followup::is_observer(
                engine.pack.catalog(),
                ability,
            ) {
                captured.push(TypedValue::Object(ObjectReference::Live(combatant)));
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(aura),
                controller: aura_controller,
                caused_by,
                captured,
            });
        }
    }
    Ok(())
}

fn controller_matches(
    query: super::query::RulesQuery<'_>,
    scope: TriggerControllerScope,
    source_controller: vizier_core::PlayerId,
    subject_controller: Option<vizier_core::PlayerId>,
) -> bool {
    match scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => subject_controller == Some(source_controller),
        TriggerControllerScope::OpponentOfSourceController => subject_controller
            .is_some_and(|subject| query.players_are_opponents(source_controller, subject)),
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => false,
    }
}

/// Capture the actual attached combatant at declaration, so later detachment,
/// control changes and departures cannot substitute another trigger subject.
pub(super) fn observe_declaration(
    engine: &MagicEngine,
    combatant: ObjectId,
    (event, opponents): (vizier_content_magic::TriggerEventKind, &[ObjectId]),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    for aura in query.attachments(combatant) {
        let controller = query
            .current_characteristics(aura)
            .map_err(|_| EngineFault::Characteristics)?
            .controller
            .ok_or(EngineFault::TriggerPlayer)?;
        for ability in super::combat_trigger_definitions::definitions(engine, aura, event)? {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            if trigger.subject != TriggerSubject::AttachedObject
                || trigger.controller_scope != TriggerControllerScope::Any
                || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
                // "Becomes blocked by one or more colorless creatures"
                // tests the blockers, once for the attacker (rule 509.3d).
                || !trigger.object_filter.as_ref().is_none_or(|predicate| {
                    opponents.iter().any(|opponent| {
                        predicate_matches(
                            query,
                            predicate,
                            controller,
                            None,
                            &TargetRef::Object(*opponent),
                        )
                    })
                })
                || trigger.exclude_source
                || !trigger.captures.is_empty()
                || !ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Battlefield)
            {
                continue;
            }
            let observed = ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(aura),
                controller,
                caused_by,
                captured: vec![TypedValue::Object(ObjectReference::Live(combatant))],
            };
            // An intervening "if" is tested as the event happens (rule 603.4).
            if super::trigger_condition::event::holds_in(query, &observed)?
                && super::trigger_condition::boundary_holds_with_captures(
                    query,
                    &observed.source,
                    controller,
                    &observed.ability,
                    &observed.captured,
                )?
            {
                output.push(observed);
            }
        }
    }
    Ok(())
}
