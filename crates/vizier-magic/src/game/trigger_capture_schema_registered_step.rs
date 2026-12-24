use super::{distinct, integer};
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityLinkRole, CounterKind, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, SelectorKind, ValueType};

pub(super) fn valid(ability: &AbilityDefinition, program: &Program, values: &[TypedValue]) -> bool {
    let trigger = ability.trigger.as_ref().expect("checked trigger");
    if ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && trigger.subject == TriggerSubject::Any
    {
        if vizier_content_magic::combat_destruction_followup::is_observation(program) {
            return trigger.step == Some(TriggerStep::EndOfCombat)
                && matches!(values, [TypedValue::Object(other), TypedValue::Object(combatant)] if other != combatant);
        }
        if trigger.step == Some(TriggerStep::End)
            && vizier_content_magic::scheduled_face_down_source(program)
            && matches!(values, [TypedValue::Object(_)])
        {
            return true;
        }
        if super::super::super::effect_capture_layout::scheduled_capture_boundary(program, values)
            .is_some_and(|boundary| Some(TriggerStep::from(boundary.step)) == trigger.step)
        {
            return true;
        }
        if trigger.step == Some(TriggerStep::End) && counter_rider(program, values) {
            return true;
        }
        if trigger.step == Some(TriggerStep::EndOfCombat) && combat_payment(program, values) {
            return true;
        }
    }
    ability
        .link
        .is_some_and(|link| link.role == vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE)
        && trigger.subject == TriggerSubject::Any
        && trigger.step == Some(TriggerStep::End)
        && vizier_content_magic::combat_destruction_followup::is_destruction(program)
        && matches!(values, [TypedValue::Object(_)])
}

/// A step payload that binds only players reads no capture of its creator,
/// and the registration keeps none (rule 603.7c).
pub(super) fn capture_free(
    ability: &AbilityDefinition,
    payload: &Program,
    values: &[TypedValue],
) -> bool {
    values.is_empty()
        && ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.subject == TriggerSubject::Any
                && trigger.step.is_some()
        })
        && payload
            .parameters
            .iter()
            .all(|parameter| parameter.value_type == ValueType::Player)
}

pub(in crate::game) fn counter_rider<O, C>(program: &Program, values: &[TypedValue<O, C>]) -> bool {
    let [target, armed] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated, ..
        },
        shield,
        counter,
        divisor,
        Operation::ApplyAction {
            kind: ActionKind::PreventionShieldWithCounterRider,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let (
        Some((shield_register, maximum)),
        Some((counter_register, tag)),
        Some((divisor_register, divisor)),
    ) = (integer(shield), integer(counter), integer(divisor))
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && armed.value_type == ValueType::Ability
        && validated == target
        && maximum > 0
        && divisor > 0
        && CounterKind::from_runtime_tag(tag).is_some()
        && inputs.as_slice()
            == [
                *target,
                shield_register,
                counter_register,
                divisor_register,
                *armed,
            ]
        && distinct(&[
            *target,
            *armed,
            shield_register,
            counter_register,
            divisor_register,
        ])
        && matches!(values,
            [TypedValue::Object(_) | TypedValue::Player(_), TypedValue::Integer(amount)]
                if (0..=maximum).contains(&amount.get()))
}

fn combat_payment(program: &Program, values: &[TypedValue]) -> bool {
    let [armed] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: selected,
            maximum: 1024,
        },
        cost,
        multiplier,
        Operation::ConstBool {
            out: choice,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::CombatTargetPaymentChoice,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1024,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let (Some((cost_register, cost)), Some((multiplier_register, multiplier))) =
        (integer(cost), integer(multiplier))
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && armed.value_type == ValueType::Ability
        && targets.value_type == ValueType::TargetSet
        && choice.value_type == ValueType::Bool
        && selected.as_slice() == [*armed]
        && inputs.as_slice()
            == [
                *armed,
                *targets,
                cost_register,
                multiplier_register,
                *choice,
            ]
        && cost > 0
        && multiplier > 0
        && distinct(&[
            *armed,
            *targets,
            cost_register,
            multiplier_register,
            *choice,
        ])
        && matches!(values, [TypedValue::Object(_)])
}
