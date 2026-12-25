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
    excess: &std::collections::BTreeMap<vizier_core::ObjectId, i64>,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let face_up = super::triggers::step_sources::face_up_cards(query);
    let permanents = query.battlefield_ability_sources(battlefield);
    for candidate in permanents.iter().copied().chain(face_up) {
        let source = &candidate;
        match query.object(*source).map(|row| &row.role) {
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out => {}
            Some(ObjectRole::ZoneCard) => {}
            Some(
                ObjectRole::Permanent(_)
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. },
            )
            | None => continue,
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
            validate_trigger(query, trigger)?;
            if subject_dispatch::collect(super::token_damage_trigger::Input {
                query,
                damage,
                excess,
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
                            captured: if captures_event_amount(query.pack.catalog(), ability) {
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
                    let needs_amount = captures_event_amount(query.pack.catalog(), ability);
                    let mut received = crate::state::GameInt::ZERO;
                    for recipient in damage
                        .assignments
                        .iter()
                        .flat_map(|assignment| &assignment.recipients)
                        .filter(|recipient| recipient_in_game(query, recipient))
                    {
                        if let DamageRecipient::Object { object, amount } = recipient
                            && *object == *source
                            && *amount > crate::state::GameInt::ZERO
                        {
                            received = received
                                .checked_add(*amount)
                                .map_err(|_| EngineFault::ProgramEvaluation)?;
                            if !needs_amount {
                                break;
                            }
                        }
                    }
                    if received > crate::state::GameInt::ZERO {
                        output.push(ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: ObjectReference::Live(*source),
                            controller,
                            caused_by,
                            captured: if needs_amount {
                                vec![TypedValue::Integer(received)]
                            } else {
                                Vec::new()
                            },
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
    subject_dispatch::matching::collect_graveyard(query, (damage, excess, caused_by), output)?;
    subject_dispatch::matching::collect_emblems(query, (damage, excess, caused_by), output)?;
    super::ring::observe_damage(query, damage, caused_by, output)?;
    delayed::collect(query, damage, excess, caused_by, output)?;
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

/// The excess of each damaged permanent, read before the damage (rule
/// 120.10) and only while an ability on the board or a created watcher counts
/// it. A release with no such ability pays one flag test. Else the work is one
/// read of the abilities of each permanent that can observe.
pub(super) fn excess_before(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
) -> Result<std::collections::BTreeMap<vizier_core::ObjectId, i64>, EngineFault> {
    if !query.pack.watches_excess_damage() || !excess_is_watched(query)? {
        return Ok(std::collections::BTreeMap::new());
    }
    super::damage_outcome::excess_by_object(query, damage)
}

fn excess_is_watched(query: RulesQuery<'_>) -> Result<bool, EngineFault> {
    let counts = |id| {
        query
            .pack
            .catalog()
            .ability(id)
            .and_then(|ability| ability.trigger.as_ref())
            .is_some_and(|trigger| {
                matches!(
                    trigger.subject,
                    TriggerSubject::MatchingDamage(watch) if watch.watches_excess()
                )
            })
    };
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.abilities.iter().any(|id| counts(*id)) {
            return Ok(true);
        }
    }
    Ok(query.effects().any(|(_, effect)| {
        matches!(&effect.kind, crate::state::EffectKind::DelayedTrigger(delayed) if counts(delayed.ability))
    }))
}

#[cfg(test)]
#[path = "damage_excess_tests.rs"]
mod excess_tests;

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

fn validate_trigger(
    query: RulesQuery<'_>,
    trigger: &vizier_content_magic::TriggerDefinition,
) -> Result<(), EngineFault> {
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
                    | TriggerSubject::ControlledCreatureCombatDamage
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
    // The command boundary and resolution both evaluate a condition on the
    // source and its controller (rule 603.4). The combat recipient stays a
    // distinct resolution parameter (for example, a discard after combat
    // damage). An attached-object subject would give such a program the host.
    // "That player", the recipient of the hit, can follow them under its role.
    let unsupported_condition = trigger.condition_program.is_some_and(|id| {
        trigger.subject == TriggerSubject::AttachedObject
            || !query.pack.catalog().program(id).is_some_and(|program| {
                let event = vizier_content_magic::event_parameter(
                    program,
                    vizier_content_magic::EventRole::Player,
                );
                let is_player = |register: &vizier_rules::Register| {
                    register.value_type == vizier_rules::ValueType::Player
                };
                let is_object = |register: &vizier_rules::Register| {
                    register.value_type == vizier_rules::ValueType::Object
                };
                // A condition of the event itself reads facts of the hit, and
                // the boundary tests it (rule 603.2).
                if program.kind == vizier_rules::ProgramKind::TriggerEventCondition {
                    return true;
                }
                // A creature's hit on a player keeps its dealer for a
                // condition that names it by role, and no player.
                if matches!(
                    trigger.subject,
                    TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                        | TriggerSubject::ControlledCreatureCombatDamage
                ) && event.is_none()
                    && vizier_content_magic::reads_event_values(program)
                {
                    return program.kind == vizier_rules::ProgramKind::TriggerCondition;
                }
                program.kind == vizier_rules::ProgramKind::TriggerCondition
                    && match program.parameters.as_slice() {
                        [player] => is_player(player),
                        [source, player] if Some(*player) != event => {
                            is_object(source) && is_player(player)
                        }
                        [player, observed] => is_player(player) && Some(*observed) == event,
                        [source, player, observed] => {
                            is_object(source) && is_player(player) && Some(*observed) == event
                        }
                        _ => false,
                    }
            })
    });
    if unsupported_condition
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

/// Whether the ability reads the amount of its event, so that the observer
/// stores it. An observer of another event uses the same test.
pub(super) fn captures_event_amount(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    // A condition of the event can test the amount too (rule 603.2).
    let tested = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.condition_program)
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            vizier_content_magic::event_parameter(program, vizier_content_magic::EventRole::Amount)
                .is_some()
        });
    // An integer resolution parameter reads the observed amount. A number chosen on resolution has its own binding.
    tested
        || ability.resolution_number_choice.is_none()
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|program| {
                    program
                        .parameters
                        .iter()
                        .any(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
                })
}

/// The object of a watched damage event that the resolving program names.
/// The watch stores that one object.
pub(super) fn watched_object(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> Option<vizier_content_magic::EventRole> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))?;
    [
        vizier_content_magic::EventRole::Dealer,
        vizier_content_magic::EventRole::Object,
    ]
    .into_iter()
    .find(|role| vizier_content_magic::event_parameter(program, *role).is_some())
}

#[cfg(test)]
#[path = "damage_trigger_mana_tests.rs"]
mod mana_tests;
