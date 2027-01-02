//! Typed trigger-condition parameter binding, shared by observation and resolution.

use super::super::{EngineFault, evaluator::RuntimeValue, query::RulesQuery};
use crate::state::ObjectReference;
use vizier_content_magic::{EventRole, TriggerDefinition, event_parameter};
use vizier_core::PlayerId;
use vizier_rules::{Program, ValueType};

pub(super) fn for_program(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    trigger: &TriggerDefinition,
    program: &Program,
    captured: &[crate::state::TypedValue],
    ability: vizier_content_magic::AbilityDefId,
) -> Result<Option<Vec<RuntimeValue>>, EngineFault> {
    if vizier_content_magic::is_departed_counter_condition(program) {
        use vizier_content_magic::{AbilityZone, TriggerCapture, TriggerEventKind, TriggerSubject};
        if trigger.event != TriggerEventKind::ZoneChange
            || trigger.from_zone != Some(AbilityZone::Battlefield)
        {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        let donor = match trigger.captures.as_slice() {
            [] if trigger.subject == TriggerSubject::Source => source,
            [TriggerCapture::ZoneChangePredecessor] => {
                let [crate::state::TypedValue::Object(observed)] = captured else {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                };
                observed
            }
            _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
        };
        return Ok(matches!(donor, ObjectReference::LastKnown(_))
            .then(|| vec![RuntimeValue::Object(donor.clone())]));
    }
    // A delayed trigger over held objects asks about that set (603.7c). An
    // object that left is kept as it last existed, which no zone holds.
    if matches!(program.parameters.as_slice(), [held] if held.value_type == ValueType::ObjectSet) {
        return held_objects(captured).map(|held| Some(vec![RuntimeValue::ObjectSet(held)]));
    }
    if vizier_content_magic::reads_event_values(program) {
        return by_role(query, source, controller, program, captured);
    }
    // A cast trigger keeps the mana spent on the spell (rule 601.2h), so both
    // checks of an intervening "if" read it. A source that left is read as it
    // last existed (rules 603.4 and 608.2h). The program names the source if it
    // reads it, then the controller, then the payment.
    if matches!(trigger.captures.as_slice(), [capture] if capture.is_spell_payment())
        && trigger.subject != vizier_content_magic::TriggerSubject::AttachedObject
        && source_controller_payment(&program.parameters)
    {
        // A body that names the caster stores that player first.
        let values = match captured {
            [crate::state::TypedValue::Player(_), rest @ ..] => rest,
            all => all,
        };
        let [
            crate::state::TypedValue::Object(_),
            crate::state::TypedValue::Integer(paid),
        ] = values
        else {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        };
        if query.reference_object(source).is_none() {
            return Ok(None);
        }
        return program
            .parameters
            .iter()
            .map(|parameter| {
                if parameter.value_type == ValueType::Object {
                    Some(RuntimeValue::Object(source.clone()))
                } else if parameter.value_type == ValueType::Player {
                    Some(RuntimeValue::Player(controller))
                } else {
                    (parameter.value_type == ValueType::Int).then(|| RuntimeValue::Int(paid.get()))
                }
            })
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or(EngineFault::TriggerConditionProgramUnhandled);
    }
    // A condition on the captured controller has no dependency on its source
    // surviving. Two-object contracts retain both live and last-known references;
    // the remaining object-dependent contracts require a live subject.
    if matches!(program.parameters.as_slice(), [player] if player.value_type == ValueType::Player) {
        return Ok(Some(vec![RuntimeValue::Player(controller)]));
    }
    // The step boundary supplies its active player, and the trigger
    // retains that same player until its ability resolves.
    if trigger.event == vizier_content_magic::TriggerEventKind::StepOrPhase
        && matches!(program.parameters.as_slice(), [controller, active]
            if controller.value_type == ValueType::Player && active.value_type == ValueType::Player)
    {
        let [crate::state::TypedValue::Player(active), ..] = captured else {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        };
        return Ok(Some(vec![
            RuntimeValue::Player(controller),
            RuntimeValue::Player(*active),
        ]));
    }
    if matches!(program.parameters.as_slice(), [source, observed]
        if source.value_type == ValueType::Object && observed.value_type == ValueType::Object)
    {
        let [crate::state::TypedValue::Object(observed)] = captured else {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        };
        if query.reference_object(source).is_none() || query.reference_object(observed).is_none() {
            return Ok(None);
        }
        return Ok(Some(vec![
            RuntimeValue::Object(source.clone()),
            RuntimeValue::Object(observed.clone()),
        ]));
    }
    // A two-parameter source condition may compare another permanent's
    // identity with the source. If it has left, its last-known reference
    // still identifies that incarnation (rules 400.7 and 608.2h).
    if trigger.subject == vizier_content_magic::TriggerSubject::Source
        && matches!(source, ObjectReference::LastKnown(_))
        && matches!(program.parameters.as_slice(), [object, player]
            if object.value_type == ValueType::Object && player.value_type == ValueType::Player)
    {
        return Ok(query.reference_object(source).map(|_| {
            vec![
                RuntimeValue::Object(source.clone()),
                RuntimeValue::Player(controller),
            ]
        }));
    }
    // A test on the source's characteristics reads its last-known
    // information after it leaves, for any event (rules 113.7a and 608.2h).
    // A test that never reads the source needs it even less.
    if trigger.subject != vizier_content_magic::TriggerSubject::AttachedObject
        && matches!(source, ObjectReference::LastKnown(_))
        && (vizier_content_magic::tests_source_object(program)
            || vizier_content_magic::ignores_source_object(program))
    {
        return Ok(query.reference_object(source).map(|_| {
            vec![
                RuntimeValue::Object(source.clone()),
                RuntimeValue::Player(controller),
            ]
        }));
    }
    // Attachment conditions use the same current-or-last-known Aura relation
    // as resolution effects. A source departure does not erase its ability.
    if trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
        && matches!(program.parameters.as_slice(), [target] if target.value_type == ValueType::Target)
    {
        return Ok(
            super::super::query::attached_object_for_reference(query, source)
                .filter(|object| query.object(*object).is_some())
                .map(|object| {
                    vec![RuntimeValue::Target(crate::state::TargetRef::Object(
                        object,
                    ))]
                }),
        );
    }
    let &ObjectReference::Live(live_source) = source else {
        if trigger.subject != vizier_content_magic::TriggerSubject::AttachedObject
            && *program == vizier_content_magic::source_did_not_attack_condition()
        {
            return Ok(query.reference_object(source).map(|_| {
                vec![
                    RuntimeValue::Object(source.clone()),
                    RuntimeValue::Player(controller),
                ]
            }));
        }
        return Ok(None);
    };
    let source = &live_source;
    if query.object(*source).is_none() {
        return Ok(None);
    }
    let condition_object =
        if trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject {
            query
                .attached_object(*source)
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?
        } else {
            *source
        };
    let parameters = match program.parameters.as_slice() {
        [object, player, definition]
            if object.value_type == ValueType::Object
                && player.value_type == ValueType::Player
                && definition.value_type == ValueType::Ability =>
        {
            vec![
                RuntimeValue::Object(ObjectReference::Live(condition_object)),
                RuntimeValue::Player(controller),
                RuntimeValue::Ability(ability),
            ]
        }
        [object, player, definition]
            if object.value_type == ValueType::Object
                && player.value_type == ValueType::Player
                && definition.value_type == ValueType::Ability =>
        {
            vec![
                RuntimeValue::Object(ObjectReference::Live(condition_object)),
                RuntimeValue::Player(controller),
                RuntimeValue::Ability(ability),
            ]
        }
        [parameter] if parameter.value_type == vizier_rules::ValueType::Target => {
            vec![RuntimeValue::Target(crate::state::TargetRef::Object(
                condition_object,
            ))]
        }
        [object, amount]
            if object.value_type == ValueType::Object
                && amount.value_type == ValueType::Int
                && matches!(trigger.captures.as_slice(), [capture] if capture.is_spell_payment()) =>
        {
            let [
                crate::state::TypedValue::Object(_),
                crate::state::TypedValue::Integer(paid),
            ] = captured
            else {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            };
            vec![
                RuntimeValue::Object(ObjectReference::Live(condition_object)),
                RuntimeValue::Int(paid.get()),
            ]
        }
        [object, player]
            if object.value_type == vizier_rules::ValueType::Object
                && player.value_type == vizier_rules::ValueType::Player =>
        {
            vec![
                RuntimeValue::Object(ObjectReference::Live(condition_object)),
                RuntimeValue::Player(controller),
            ]
        }
        // A condition that reads only the turn or the game takes no operand.
        [] => Vec::new(),
        [object] if object.value_type == vizier_rules::ValueType::Object => {
            vec![RuntimeValue::Object(ObjectReference::Live(
                condition_object,
            ))]
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    Ok(Some(parameters))
}

/// The objects that a delayed trigger holds, which are all that it captured.
fn held_objects(
    captured: &[crate::state::TypedValue],
) -> Result<Vec<ObjectReference>, EngineFault> {
    captured
        .iter()
        .map(|value| {
            if let crate::state::TypedValue::Object(object) = value {
                Ok(object.clone())
            } else {
                Err(EngineFault::TriggerConditionProgramUnhandled)
            }
        })
        .collect()
}

/// A condition that names the object or the player of the event takes it by
/// role, as a resolving program does (rule 603.4). The source and that object
/// are each given as their current or last known information (rule 608.2h).
/// `None` is information that no longer exists. The work is linear in the
/// parameters and the stored values.
fn by_role(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    program: &Program,
    captured: &[crate::state::TypedValue],
) -> Result<Option<Vec<RuntimeValue>>, EngineFault> {
    // A watched dealer has no binding here.
    if program.captures.iter().any(|capture| {
        capture.tag != EventRole::Object.capture_tag()
            && capture.tag != EventRole::Player.capture_tag()
            && capture.tag != EventRole::Amount.capture_tag()
    }) {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let event_object = event_parameter(program, EventRole::Object);
    let event_player = event_parameter(program, EventRole::Player);
    let event_amount = event_parameter(program, EventRole::Amount);
    if event_object.is_none() && event_player.is_none() && event_amount.is_none() {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let mut values = Vec::with_capacity(program.parameters.len());
    for parameter in &program.parameters {
        let value = if Some(*parameter) == event_object {
            let observed = captured
                .iter()
                .find_map(|value| {
                    if let crate::state::TypedValue::Object(object) = value {
                        Some(object)
                    } else {
                        None
                    }
                })
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?;
            query
                .information_reference(observed)
                .map(RuntimeValue::Object)
        } else if Some(*parameter) == event_player {
            let player = captured
                .iter()
                .find_map(|value| {
                    if let crate::state::TypedValue::Player(player) = value {
                        Some(*player)
                    } else {
                        None
                    }
                })
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?;
            Some(RuntimeValue::Player(player))
        } else if Some(*parameter) == event_amount {
            let amount = captured
                .iter()
                .find_map(|value| {
                    if let crate::state::TypedValue::Integer(amount) = value {
                        Some(amount.get())
                    } else {
                        None
                    }
                })
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?;
            Some(RuntimeValue::Int(amount))
        } else if parameter.value_type == ValueType::Object {
            query
                .information_reference(source)
                .map(RuntimeValue::Object)
        } else if parameter.value_type == ValueType::Player {
            Some(RuntimeValue::Player(controller))
        } else {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        };
        let Some(value) = value else {
            return Ok(None);
        };
        values.push(value);
    }
    Ok(Some(values))
}

/// Whether the parameters are an optional source, the controller and the mana
/// spent on the triggering spell.
fn source_controller_payment(parameters: &[vizier_rules::Register]) -> bool {
    let rest = match parameters {
        [source, rest @ ..] if source.value_type == ValueType::Object => rest,
        all => all,
    };
    matches!(rest, [controller, paid]
        if controller.value_type == ValueType::Player && paid.value_type == ValueType::Int)
}

#[cfg(test)]
#[path = "trigger_condition_parameters_tests.rs"]
mod tests;
