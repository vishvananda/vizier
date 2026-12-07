use vizier_content_magic::{
    TargetPredicate, TriggerCapture, TriggerControllerScope, TriggerDefinition, TriggerSubject,
};
use vizier_core::PlayerId;

use super::super::query::RulesQuery;
use super::super::triggers::ObservedTrigger;
use super::EngineFault;
use crate::state::{DamageEvent, DamageRecipient, ObjectReference, TypedValue};
use vizier_rules::ValueType;

#[cfg(test)]
#[path = "damage_triggers_attached_tests.rs"]
pub(in crate::game) mod tests;

pub(super) struct Input<'query, 'data> {
    pub(super) query: RulesQuery<'query>,
    pub(super) damage: &'data DamageEvent,
    pub(super) caused_by: vizier_core::EventSeq,
    pub(super) output: &'data mut Vec<ObservedTrigger>,
    pub(super) source: vizier_core::ObjectId,
    pub(super) controller: PlayerId,
    pub(super) ability: &'query vizier_content_magic::AbilityDefinition,
    pub(super) trigger: &'query TriggerDefinition,
}

pub(super) fn collect(input: Input<'_, '_>) -> Result<(), EngineFault> {
    let Some(attached) = input.query.attached_object(input.source) else {
        return Ok(());
    };
    if let Some(contract) = player_damage_contract(input.trigger.subject) {
        return collect_player_damage(input, attached, contract);
    }
    if matches!(
        input.trigger.subject,
        TriggerSubject::DamageRecipientAttachedObject | TriggerSubject::DamagedAttachedObject
    ) {
        return collect_received_damage(input, attached);
    }
    let Input {
        query,
        damage,
        caused_by,
        output,
        source,
        controller,
        ability,
        trigger,
    } = input;
    let Some(attached) = query.attached_object(source) else {
        return Ok(());
    };
    if trigger.subject == TriggerSubject::AttachedDamageRecipientObject {
        let Some(filter @ TargetPredicate::PermanentTypes(_)) = &trigger.object_filter else {
            return Ok(());
        };
        for recipient in damage
            .assignments
            .iter()
            .filter(|assignment| query.object_reference_matches(&assignment.source, attached))
            .flat_map(|assignment| &assignment.recipients)
        {
            let crate::state::DamageRecipient::Object { object, amount } = recipient else {
                continue;
            };
            if *amount <= crate::state::GameInt::ZERO
                || !query.current_characteristics(*object).is_ok_and(|current| {
                    let TargetPredicate::PermanentTypes(types) = filter else {
                        return false;
                    };
                    types
                        .iter()
                        .any(|kind| current.type_line.card_types.contains(kind))
                })
            {
                continue;
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller,
                caused_by,
                captured: vec![TypedValue::Object(ObjectReference::Live(*object))],
            });
        }
        return Ok(());
    }
    if trigger.captures == [TriggerCapture::DamageRecipientObject] {
        let Some(creature) = query.pack.creature_type() else {
            return Ok(());
        };
        if trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature])) {
            return Ok(());
        }
        for assignment in &damage.assignments {
            if !query.object_reference_matches(&assignment.source, attached) {
                continue;
            }
            for recipient in &assignment.recipients {
                let DamageRecipient::Object { object, amount } = recipient else {
                    continue;
                };
                if *amount <= crate::state::GameInt::ZERO
                    || !super::recipient_in_game(query, recipient)
                    || !query
                        .current_characteristics(*object)
                        .is_ok_and(|current| current.type_line.card_types.contains(&creature))
                {
                    continue;
                }
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(source),
                    controller,
                    caused_by,
                    captured: vec![
                        TypedValue::Player(controller),
                        TypedValue::Integer(*amount),
                        TypedValue::Object(ObjectReference::Live(*object)),
                    ],
                });
            }
        }
        return Ok(());
    }
    if trigger.object_filter == Some(TargetPredicate::Player)
        && trigger.controller_scope == TriggerControllerScope::Any
    {
        for assignment in &damage.assignments {
            if !query.object_reference_matches(&assignment.source, attached) {
                continue;
            }
            for recipient in &assignment.recipients {
                let DamageRecipient::Player { player, amount, .. } = recipient else {
                    continue;
                };
                if *amount <= crate::state::GameInt::ZERO
                    || !super::recipient_in_game(query, recipient)
                {
                    continue;
                }
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(source),
                    controller,
                    caused_by,
                    captured: vec![TypedValue::Player(*player), TypedValue::Integer(*amount)],
                });
            }
        }
        return Ok(());
    }
    let total = damage
        .assignments
        .iter()
        .filter(|assignment| query.object_reference_matches(&assignment.source, attached))
        .try_fold(crate::state::GameInt::ZERO, |total, assignment| {
            let amount = if trigger.object_filter == Some(TargetPredicate::Player) {
                assignment_player_total(query, assignment, controller, false)?
            } else if trigger.object_filter == Some(TargetPredicate::OpponentPlayer) {
                assignment_player_total(query, assignment, controller, true)?
            } else {
                assignment_total(query, assignment)?
            };
            total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })?;
    if total <= crate::state::GameInt::ZERO {
        return Ok(());
    }
    let capture_player = if trigger.object_filter == Some(TargetPredicate::Player) {
        let Some(player) = super::super::trigger_reference::reference_controller(
            query,
            &ObjectReference::Live(attached),
        ) else {
            return Ok(());
        };
        player
    } else {
        controller
    };
    output.push(ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: ObjectReference::Live(source),
        controller,
        caused_by,
        captured: vec![
            attached_damage_subject_capture(
                trigger_resolution_first_parameter(query, ability)?,
                attached,
                capture_player,
            )?,
            TypedValue::Integer(total),
        ],
    });
    Ok(())
}

fn trigger_resolution_first_parameter(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
) -> Result<ValueType, EngineFault> {
    ability
        .programs
        .resolution
        .and_then(|id| query.pack.catalog().program(id))
        .and_then(|program| program.parameters.first())
        .map(|parameter| parameter.value_type)
        .ok_or(EngineFault::ProgramEvaluation)
}

fn attached_damage_subject_capture(
    parameter: ValueType,
    attached: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
) -> Result<TypedValue, EngineFault> {
    if parameter == ValueType::Object {
        Ok(TypedValue::Object(ObjectReference::Live(attached)))
    } else if parameter == ValueType::Player {
        Ok(TypedValue::Player(player))
    } else {
        Err(EngineFault::ProgramEvaluation)
    }
}

fn assignment_total(
    query: RulesQuery<'_>,
    assignment: &crate::state::DamageSourceAssignment,
) -> Result<crate::state::GameInt, EngineFault> {
    assignment
        .recipients
        .iter()
        .filter(|recipient| super::recipient_in_game(query, recipient))
        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
            let amount = match recipient {
                crate::state::DamageRecipient::Player { amount, .. }
                | crate::state::DamageRecipient::Object { amount, .. } => *amount,
            };
            if amount <= crate::state::GameInt::ZERO {
                return Ok(total);
            }
            total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })
}

fn assignment_player_total(
    query: RulesQuery<'_>,
    assignment: &crate::state::DamageSourceAssignment,
    player: PlayerId,
    opponents: bool,
) -> Result<crate::state::GameInt, EngineFault> {
    assignment
        .recipients
        .iter()
        .filter(|recipient| super::recipient_in_game(query, recipient))
        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
            let crate::state::DamageRecipient::Player {
                player: recipient_player,
                amount,
                ..
            } = recipient
            else {
                return Ok(total);
            };
            let matches = if opponents {
                query.players_are_opponents(player, *recipient_player)
            } else {
                *recipient_player == player
            };
            if !matches || *amount <= crate::state::GameInt::ZERO {
                return Ok(total);
            }
            total
                .checked_add(*amount)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })
}

fn collect_received_damage(
    input: Input<'_, '_>,
    attached: vizier_core::ObjectId,
) -> Result<(), EngineFault> {
    let retain_amount = input.trigger.subject == TriggerSubject::DamageRecipientAttachedObject;
    let Input {
        query,
        damage,
        caused_by,
        output,
        source,
        controller,
        ability,
        ..
    } = input;
    let total = damage
        .assignments
        .iter()
        .flat_map(|assignment| &assignment.recipients)
        .try_fold(crate::state::GameInt::ZERO, |total, recipient| {
            if let crate::state::DamageRecipient::Object { object, amount, .. } = recipient
                && *object == attached
                && *amount > crate::state::GameInt::ZERO
                && super::recipient_in_game(query, recipient)
            {
                if retain_amount {
                    total
                        .checked_add(*amount)
                        .map_err(|_| EngineFault::ProgramEvaluation)
                } else {
                    Ok(*amount)
                }
            } else {
                Ok(total)
            }
        })?;
    if total > crate::state::GameInt::ZERO {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: if retain_amount {
                vec![
                    TypedValue::Object(ObjectReference::Live(attached)),
                    TypedValue::Integer(total),
                ]
            } else {
                Vec::new()
            },
        });
    }
    Ok(())
}

include!("damage_triggers_attached_player.rs");
