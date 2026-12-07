//! Typed trigger-condition parameter binding, shared by observation and resolution.

use super::super::{EngineFault, evaluator::RuntimeValue, query::RulesQuery};
use crate::state::ObjectReference;
use vizier_content_magic::TriggerDefinition;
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
    // A condition on the captured controller has no dependency on its source
    // surviving. Two-object contracts retain both live and last-known references;
    // the remaining object-dependent contracts require a live subject.
    if matches!(program.parameters.as_slice(), [player] if player.value_type == ValueType::Player) {
        return Ok(Some(vec![RuntimeValue::Player(controller)]));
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
                && trigger.captures == [vizier_content_magic::TriggerCapture::SpellManaSpent] =>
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
        [object] if object.value_type == vizier_rules::ValueType::Object => {
            vec![RuntimeValue::Object(ObjectReference::Live(
                condition_object,
            ))]
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    Ok(Some(parameters))
}
