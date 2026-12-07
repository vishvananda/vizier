//! A complete active-player capture followed by a separately checked payload.

use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, CapturedRuleKind, DurationKind, Operation, Program,
    ProgramKind, QueryKind, ScheduleBoundaryKind, ValueType,
};

use super::schedule_decode::action;
use crate::{AbilityDefinition, AbilityKind};

pub(super) struct Schedule {
    pub boundary: ScheduleBoundaryKind,
    pub attack_duration: Option<DurationKind>,
}

pub(super) fn plain_ability(ability: &AbilityDefinition) -> bool {
    ability.activation.is_none()
        && ability.additional_costs.is_empty()
        && ability.target_count_cost_increase.is_none()
        && ability.variable_mana_requirement.is_none()
        && ability.variable_maximum.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.resolution_objects.is_empty()
        && ability.resolution_mana_spend_restrictions.is_empty()
        && ability.static_contributions.is_empty()
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.token_definitions.is_empty()
        && ability.programs.condition.is_none()
        && ability.programs.cost.is_none()
        && ability.programs.replacement.is_none()
        && ability.programs.continuous.is_empty()
}

pub(super) fn decode(ability: &AbilityDefinition, program: &Program) -> Option<Schedule> {
    if ability.kind != AbilityKind::Spell
        || ability.trigger.is_some()
        || !plain_ability(ability)
        || program.kind != ProgramKind::Resolution
    {
        return None;
    }
    let [ability_register] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::Query {
            out: player,
            kind: QueryKind::ActivePlayer,
            inputs,
        },
        Operation::AsTarget { out: target, input },
        Operation::Capture { capture_tag, value },
        remainder @ ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let expected = [CaptureSpec {
        tag: *capture_tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }];
    if ability_register.value_type != ValueType::Ability
        || player.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || !inputs.is_empty()
        || input != player
        || value != target
        || program.captures != expected
        || ability.captures != expected
    {
        return None;
    }
    let (attack_duration, remainder) = match remainder {
        [
            Operation::ConstDuration {
                out: duration,
                value,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::AttackIfAble,
            },
            operation,
            rest @ ..,
        ] if duration.value_type == ValueType::Duration
            && rule.value_type == ValueType::CapturedRule
            && action(
                operation,
                ActionKind::CreateRuleEffect,
                &[*rule, *target, *duration],
            ) =>
        {
            (Some(value.clone()), rest)
        }
        _ => (None, remainder),
    };
    let [
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        operation,
        Operation::Return,
    ] = remainder
    else {
        return None;
    };
    (boundary.value_type == ValueType::ScheduleBoundary
        && action(
            operation,
            ActionKind::ScheduleProgram,
            &[*ability_register, *boundary],
        ))
    .then_some(Schedule {
        boundary: *value,
        attack_duration,
    })
}
