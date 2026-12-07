use vizier_content_magic::{
    AbilityKind, AbilityTrait, SourceTapCondition, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_core::EventSeq;

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{
    DamageEvent, DamageRecipient, ObjectReference, ObjectRole, TypedValue, ZoneKind,
};

#[path = "damage_triggers_attached.rs"]
pub(in crate::game) mod attached_damage_triggers;

#[cfg(test)]
#[path = "damage_triggers_attached_opponent_tests.rs"]
mod attached_opponent_tests;

#[path = "damage_triggers_delayed.rs"]
mod delayed;

#[path = "damage_triggers_subject.rs"]
mod subject_dispatch;

#[cfg(test)]
#[path = "damage_triggers_attached_recipient_tests.rs"]
pub(in crate::game) mod attached_recipient_tests;

#[cfg(test)]
#[path = "damage_triggers_transform_tests.rs"]
pub(super) mod transform_tests;

pub(super) fn collect(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.objects_in(battlefield) {
        let Some(ObjectRole::Permanent(permanent)) = query.object(*source).map(|row| &row.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        // Current abilities include copies, mutation components and grants. Keep
        // each inherited instance and each active grant observes the event separately.
        let mut cipher =
            super::cipher::Observer::new(query, (*source, controller), (damage, caused_by));
        for ability in current_damage_abilities(query, *source, &current.abilities)? {
            if cipher.collect(ability, output)? {
                continue;
            }
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            validate_trigger(trigger)?;
            if subject_dispatch::collect(super::token_damage_trigger::Input {
                query,
                damage,
                caused_by,
                source: *source,
                controller,
                ability,
                output,
            })? {
                continue;
            }
            match (trigger.subject, trigger.object_filter.as_ref()) {
                (TriggerSubject::Any, Some(TargetPredicate::SpellOrCreatureColors(colors))) => {
                    // Each damaging object is its own subject: one observation
                    // per matching source, carrying that source's controller.
                    for assignment in &damage.assignments {
                        if !source_matches_filter(query, &assignment.source, colors) {
                            continue;
                        }
                        let total = assignment_total(query, assignment)?;
                        if total <= crate::state::GameInt::ZERO {
                            continue;
                        }
                        let Some(subject_controller) =
                            super::trigger_reference::reference_controller(
                                query,
                                &assignment.source,
                            )
                        else {
                            continue;
                        };
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: vec![
                                TypedValue::Player(subject_controller),
                                TypedValue::Integer(total),
                            ],
                        });
                    }
                }
                (
                    TriggerSubject::Source | TriggerSubject::SourceCombatDamage,
                    Some(
                        filter @ (TargetPredicate::Player
                        | TargetPredicate::PlayerOrPlaneswalker
                        | TargetPredicate::OpponentPlayer),
                    ),
                ) => {
                    for recipient in damage
                        .assignments
                        .iter()
                        .filter(|assignment| assignment.source == ObjectReference::Live(*source))
                        .filter(|assignment| {
                            trigger.subject != TriggerSubject::SourceCombatDamage
                                || assignment.combat
                        })
                        .flat_map(|assignment| &assignment.recipients)
                        .filter(|recipient| recipient_in_game(query, recipient))
                    {
                        let DamageRecipient::Player { player, amount, .. } = recipient else {
                            continue;
                        };
                        if *amount <= crate::state::GameInt::ZERO
                            || (*filter == TargetPredicate::OpponentPlayer
                                && !query.players_are_opponents(controller, *player))
                        {
                            continue;
                        }
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: if captures_damage_amount(query.pack.catalog(), ability) {
                                vec![TypedValue::Player(*player), TypedValue::Integer(*amount)]
                            } else {
                                vec![TypedValue::Player(*player)]
                            },
                        });
                    }
                }
                (TriggerSubject::Source, None) => {
                    let total = damage
                        .assignments
                        .iter()
                        .filter(|assignment| assignment.source == ObjectReference::Live(*source))
                        .flat_map(|assignment| &assignment.recipients)
                        .filter(|recipient| recipient_in_game(query, recipient))
                        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
                            let amount = match recipient {
                                DamageRecipient::Player { amount, .. }
                                | DamageRecipient::Object { amount, .. } => *amount,
                            };
                            if amount <= crate::state::GameInt::ZERO {
                                return Ok(total);
                            }
                            total
                                .checked_add(amount)
                                .map_err(|_| EngineFault::ProgramEvaluation)
                        })?;
                    if total > crate::state::GameInt::ZERO {
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: vec![
                                TypedValue::Player(controller),
                                TypedValue::Integer(total),
                            ],
                        });
                    }
                }
                (TriggerSubject::DamageRecipientSource, None) => {
                    // One damage event may contain several simultaneous sources.
                    // The source was dealt damage once, regardless of that count.
                    let received_damage = damage
                        .assignments
                        .iter()
                        .flat_map(|assignment| &assignment.recipients)
                        .filter(|recipient| recipient_in_game(query, recipient))
                        .any(|recipient| {
                            matches!(recipient,
                                DamageRecipient::Object { object, amount }
                                    if *object == *source && *amount > crate::state::GameInt::ZERO
                            )
                        });
                    if received_damage {
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: Vec::new(),
                        });
                    }
                }
                (TriggerSubject::DamageRecipientController, None) => {
                    let total = damage
                        .assignments
                        .iter()
                        .flat_map(|assignment| &assignment.recipients)
                        .filter(|recipient| recipient_in_game(query, recipient))
                        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
                            let DamageRecipient::Player { player, amount, .. } = recipient else {
                                return Ok(total);
                            };
                            if *player != controller || *amount <= crate::state::GameInt::ZERO {
                                return Ok(total);
                            }
                            total
                                .checked_add(*amount)
                                .map_err(|_| EngineFault::ProgramEvaluation)
                        })?;
                    if total > crate::state::GameInt::ZERO {
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: vec![TypedValue::Integer(total)],
                        });
                    }
                }
                _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
            }
        }
    }
    delayed::collect(query, damage, caused_by, output)?;
    Ok(())
}

fn is_damage_trigger(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Triggered
        && ability.traits.contains(&AbilityTrait::TriggeredAbility)
        && ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.observes(TriggerEventKind::Damage))
        && ability.programs.resolution.is_some()
}

fn current_damage_abilities<'a>(
    query: RulesQuery<'a>,
    source: vizier_core::ObjectId,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Result<Vec<&'a vizier_content_magic::AbilityDefinition>, EngineFault> {
    let mut definitions = Vec::new();
    for id in abilities
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
    {
        let Some(ability) = query
            .pack
            .catalog()
            .ability(id)
            .filter(|ability| is_damage_trigger(ability))
        else {
            continue;
        };
        let count = query
            .ability_instance_count(source, id, abilities)
            .map_err(|_| EngineFault::Characteristics)?;
        definitions.extend(std::iter::repeat_n(ability, count));
    }
    Ok(definitions)
}

/// Totals the surviving recipients' damage from one assignment.
fn assignment_total(
    query: RulesQuery<'_>,
    assignment: &crate::state::DamageSourceAssignment,
) -> Result<crate::state::GameInt, EngineFault> {
    assignment
        .recipients
        .iter()
        .filter(|recipient| recipient_in_game(query, recipient))
        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
            let amount = match recipient {
                DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => {
                    *amount
                }
            };
            if amount <= crate::state::GameInt::ZERO {
                return Ok(total);
            }
            total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })
}

fn validate_trigger(trigger: &vizier_content_magic::TriggerDefinition) -> Result<(), EngineFault> {
    let attached_damage_scope = trigger.controller_scope
        == TriggerControllerScope::SourceController
        && ((trigger.subject == TriggerSubject::AttachedObject
            && trigger.object_filter.as_ref().is_some_and(|filter| {
                matches!(
                    filter,
                    TargetPredicate::Player | TargetPredicate::OpponentPlayer
                )
            }))
            || (matches!(
                trigger.subject,
                TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
            ) && trigger.object_filter == Some(TargetPredicate::Player))
            || ((trigger.subject == TriggerSubject::ControlledCreatureTokensCombatDamage
                || trigger.subject == TriggerSubject::ControlledEnchantedCreatureCombatDamage)
                && trigger.object_filter == Some(TargetPredicate::Player)));
    let attached_combat_scope = matches!(
        trigger.subject,
        TriggerSubject::AttachedCreatureCombatDamage | TriggerSubject::AttachedCreatureDamage
    ) && trigger.controller_scope
        == TriggerControllerScope::SourceController
        && matches!(
            trigger.object_filter,
            Some(TargetPredicate::Player | TargetPredicate::OpponentPlayer)
        );
    if trigger.condition_program.is_some()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || (trigger.controller_scope != TriggerControllerScope::Any
            && !attached_damage_scope
            && !attached_combat_scope)
        || trigger.exclude_source
    {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    Ok(())
}

fn source_matches_filter(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    colors: &[vizier_content_magic::ManaColor],
) -> bool {
    let Some(creature_type) = query.pack.creature_type() else {
        return false;
    };
    let Some(object) = query.reference_object(source) else {
        return false;
    };
    let is_creature = match &object.role {
        ObjectRole::Permanent(_) => match source {
            ObjectReference::Live(object) => query
                .current_characteristics_shared(*object)
                .is_ok_and(|current| current.type_line.card_types.contains(&creature_type)),
            ObjectReference::LastKnown(last_known) => {
                query.last_known(*last_known).is_some_and(|known| {
                    known
                        .characteristics
                        .type_line
                        .card_types
                        .contains(&creature_type)
                })
            }
        },
        _ => false,
    };
    if !is_creature && !matches!(object.role, ObjectRole::Spell(_)) {
        return false;
    }
    let current_colors = match source {
        ObjectReference::Live(object) => query
            .current_characteristics_shared(*object)
            .ok()
            .map(|current| current.colors),
        ObjectReference::LastKnown(last_known) => query
            .last_known(*last_known)
            .map(|known| known.characteristics.colors),
    };
    current_colors.is_some_and(|current| colors.iter().any(|color| current.contains(*color)))
}

pub(super) fn recipient_in_game(query: RulesQuery<'_>, recipient: &DamageRecipient) -> bool {
    match recipient {
        DamageRecipient::Player { game, player, .. } => {
            *game == query.address().game && query.player(*player).is_some()
        }
        DamageRecipient::Object { object, .. } => query.object(*object).is_some(),
    }
}

#[cfg(test)]
#[path = "damage_trigger_current_tests.rs"]
pub(super) mod current_tests;
#[cfg(test)]
#[path = "damage_triggers_recipient_tests.rs"]
mod recipient_tests;
#[cfg(test)]
pub(in crate::game) use recipient_tests::source_damage_triggers_once_per_event_only_for_positive_received_damage;

/// Only amount-consuming damage programs extend the historical capture tuple.
pub(super) fn captures_damage_amount(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            program.operations.iter().any(|op| {
                matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::AddResource,
                        inputs,
                        ..
                    } if inputs.get(2).is_some_and(|amount| program.parameters.contains(amount))
                )
            })
        })
}

#[cfg(test)]
#[path = "damage_trigger_mana_tests.rs"]
mod mana_tests;
