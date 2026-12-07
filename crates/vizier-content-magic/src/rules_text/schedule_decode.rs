//! Decode complete scheduled-effect contracts, without consulting source text.

use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, CapturedRuleKind, DurationKind, IntegerComparison,
    Operation, Program, ProgramKind, QueryKind, Register, ScheduleBoundaryKind, ValueType,
};

use crate::ManaKind;

const SOURCE_RELEASE_CAPTURE: u16 = 1;

#[derive(Clone, Copy)]
pub(super) enum Immediate {
    Continuous { target_power: bool },
    Mana { kind: ManaKind, amount: u32 },
    ContinuousAndRules { rules: [CapturedRuleKind; 2] },
    ContinuousAndRule { rule: CapturedRuleKind },
    Rule(CapturedRuleKind),
}

pub(super) struct CapturedSchedule {
    pub subject: CaptureSpec,
    pub immediate: Immediate,
    pub duration: DurationKind,
    pub boundary: Option<ScheduleBoundaryKind>,
    pub threshold: Option<u32>,
    pub source_release: bool,
}

pub(super) fn spell_cast_schedule(program: &Program) -> Option<DurationKind> {
    if program.kind != ProgramKind::Resolution || !program.captures.is_empty() {
        return None;
    }
    let [source, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstDuration {
            out: duration,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (source.value_type == ValueType::Object
        && ability.value_type == ValueType::Ability
        && *input == *source
        && target.value_type == ValueType::Target
        && duration.value_type == ValueType::Duration
        && inputs.as_slice() == [*ability, *target, *duration])
    .then(|| value.clone())
}

pub(super) fn captured_schedule(program: &Program) -> Option<CapturedSchedule> {
    if program.kind != ProgramKind::Resolution {
        return None;
    }
    let (subject, source, ability, mana_activation) = match program.parameters.as_slice() {
        [subject, ability] => (*subject, *subject, *ability, false),
        [controller, subject, ability]
            if controller.value_type == ValueType::Player
                && subject.value_type == ValueType::Object =>
        {
            (*subject, *subject, *ability, true)
        }
        [subject, ability, controller]
            if ability.value_type == ValueType::Ability
                && controller.value_type == ValueType::Player =>
        {
            (*subject, *subject, *ability, false)
        }
        [subject, source, ability] if source.value_type == ValueType::Object => {
            (*subject, *source, *ability, false)
        }
        _ => return None,
    };
    if ability.value_type != ValueType::Ability
        || !matches!(subject.value_type, ValueType::Target | ValueType::Object)
    {
        return None;
    }
    let target = subject.value_type == ValueType::Target;
    let mut operations = program.operations.as_slice();
    if target
        && !matches!(take(&mut operations)?, Operation::ValidateTarget {
        target: validated, target_spec: 1,
    } if *validated == subject)
    {
        return None;
    }
    let power = if matches!(
        operations.first(),
        Some(Operation::Query {
            kind: QueryKind::TargetPower,
            ..
        })
    ) {
        Some(power_snapshot(&mut operations, subject)?)
    } else {
        None
    };
    let mut bindings = Vec::new();
    while let Some(Operation::Capture { capture_tag, value }) = operations.first() {
        bindings.push((*capture_tag, *value));
        take(&mut operations)?;
    }
    let (immediate, duration, duration_value) =
        if let Some(mana) = mana_immediate(&mut operations, program) {
            mana
        } else {
            let Operation::ConstDuration {
                out: initial_duration,
                value,
            } = take(&mut operations)?
            else {
                return None;
            };
            let mut duration = *initial_duration;
            if duration.value_type != ValueType::Duration {
                return None;
            }
            let immediate = if action(
                take(&mut operations)?,
                ActionKind::CreateContinuousEffect,
                &[ability, duration],
            ) {
                let mut candidate = operations;
                if let Some((rules, final_duration)) =
                    continuous_and_rules(&mut candidate, subject, value)
                {
                    operations = candidate;
                    duration = final_duration;
                    Immediate::ContinuousAndRules { rules }
                } else {
                    let mut candidate = operations;
                    if let Some((rule, final_duration)) =
                        continuous_and_rule(&mut candidate, subject, value)
                    {
                        operations = candidate;
                        duration = final_duration;
                        Immediate::ContinuousAndRule { rule }
                    } else {
                        Immediate::Continuous {
                            target_power: power.is_some(),
                        }
                    }
                }
            } else {
                // The consumed operation must be the rule constant, not merely an
                // unrelated operation somewhere before a rule action.
                let index = program.operations.len() - operations.len() - 1;
                let Operation::ConstCapturedRule { out: rule, value } = &program.operations[index]
                else {
                    return None;
                };
                if power.is_some()
                    || rule.value_type != ValueType::CapturedRule
                    || !action(
                        take(&mut operations)?,
                        ActionKind::CreateRuleEffect,
                        &[*rule, subject, duration],
                    )
                {
                    return None;
                }
                Immediate::Rule(*value)
            };
            (immediate, duration, value.clone())
        };
    let (boundary, threshold, source_release, zone_change) = registration(
        operations,
        subject,
        source,
        ability,
        duration,
        mana_activation,
    )?;
    let source_mana_controller = matches!(immediate, Immediate::Mana { .. }) && !target;
    if (mana_activation && !source_mana_controller)
        || (zone_change && !target)
        || (program.parameters.len() == 3)
            != (source_mana_controller
                || (target && (zone_change || source_release || threshold.is_some())))
    {
        return None;
    }
    let subject_capture = CaptureSpec {
        tag: u16::from(zone_change),
        kind: if target {
            CaptureKind::LockedTarget
        } else {
            CaptureKind::SourceAtCreation
        },
        value_type: subject.value_type,
    };
    let mut captures = Vec::new();
    let mut expected = Vec::new();
    if zone_change {
        let retained_subject = bindings
            .first()
            .is_some_and(|(tag, value)| *tag == 0 && *value == subject);
        captures.push(CaptureSpec {
            tag: 0,
            kind: if retained_subject {
                CaptureKind::LockedTarget
            } else {
                CaptureKind::SourceAtCreation
            },
            value_type: if retained_subject {
                ValueType::Target
            } else {
                ValueType::Object
            },
        });
        expected.push((0, if retained_subject { subject } else { source }));
    }
    captures.push(subject_capture);
    expected.push((subject_capture.tag, subject));
    if let Some((nonnegative, zero)) = power {
        if !target {
            return None;
        }
        for (offset, register) in [(1, nonnegative), (2, zero)] {
            let tag = subject_capture.tag + offset;
            captures.push(CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            });
            expected.push((tag, register));
        }
    }
    if source_release {
        captures.push(CaptureSpec {
            tag: SOURCE_RELEASE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        });
        expected.push((SOURCE_RELEASE_CAPTURE, source));
    }
    if program.captures != captures || bindings != expected {
        return None;
    }
    Some(CapturedSchedule {
        subject: subject_capture,
        immediate,
        duration: duration_value,
        boundary,
        threshold,
        source_release,
    })
}

fn mana_immediate(
    operations: &mut &[Operation],
    program: &Program,
) -> Option<(Immediate, Register, DurationKind)> {
    let [
        Operation::ConstInt {
            out: resource,
            value: resource_value,
        },
        Operation::ConstInt {
            out: amount,
            value: amount_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstDuration {
            out: duration,
            value,
        },
        rest @ ..,
    ] = *operations
    else {
        return None;
    };
    let [recipient, resource_input, amount_input] = inputs.as_slice() else {
        return None;
    };
    if recipient.value_type != ValueType::Player
        || !program.parameters.contains(recipient)
        || *resource_input != *resource
        || *amount_input != *amount
        || duration.value_type != ValueType::Duration
    {
        return None;
    }
    let kind = super::decode_support::decode_mana_kind(*resource_value).ok()?;
    let amount = u32::try_from(*amount_value)
        .ok()
        .filter(|amount| *amount > 0)?;
    *operations = rest;
    Some((Immediate::Mana { kind, amount }, *duration, value.clone()))
}

fn continuous_and_rule(
    operations: &mut &[Operation],
    subject: Register,
    effect_duration: &DurationKind,
) -> Option<(CapturedRuleKind, Register)> {
    let Operation::ConstDuration {
        out: rule_duration,
        value: rule_duration_value,
    } = take(operations)?
    else {
        return None;
    };
    let Operation::ConstCapturedRule { out: rule, value } = take(operations)? else {
        return None;
    };
    if rule_duration_value != effect_duration
        || !action(
            take(operations)?,
            ActionKind::CreateRuleEffect,
            &[*rule, subject, *rule_duration],
        )
    {
        return None;
    }
    let Operation::ConstDuration {
        out: duration,
        value: final_duration,
    } = take(operations)?
    else {
        return None;
    };
    (final_duration == effect_duration).then_some((*value, *duration))
}

fn continuous_and_rules(
    operations: &mut &[Operation],
    subject: Register,
    effect_duration: &DurationKind,
) -> Option<([CapturedRuleKind; 2], Register)> {
    let mut rules = Vec::with_capacity(2);
    for _ in 0..2 {
        let Operation::ConstDuration {
            out: rule_duration,
            value: rule_duration_value,
        } = take(operations)?
        else {
            return None;
        };
        let Operation::ConstCapturedRule { out: rule, value } = take(operations)? else {
            return None;
        };
        if !action(
            take(operations)?,
            ActionKind::CreateRuleEffect,
            &[*rule, subject, *rule_duration],
        ) {
            return None;
        }
        (rule_duration_value == effect_duration).then_some(())?;
        rules.push(*value);
    }
    let Operation::ConstDuration {
        out: duration,
        value,
    } = take(operations)?
    else {
        return None;
    };
    (value == effect_duration).then_some(())?;
    Some((rules.try_into().ok()?, *duration))
}

fn power_snapshot(
    operations: &mut &[Operation],
    subject: Register,
) -> Option<(Register, Register)> {
    let [
        Operation::Query {
            out: power,
            kind: QueryKind::TargetPower,
            inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left,
            right,
        },
        rest @ ..,
    ] = *operations
    else {
        return None;
    };
    if inputs.as_slice() != [subject]
        || power != left
        || zero != right
        || [power, zero, nonnegative]
            .iter()
            .any(|register| register.value_type != ValueType::Int)
    {
        return None;
    }
    *operations = rest;
    Some((*nonnegative, *zero))
}

fn registration(
    mut operations: &[Operation],
    subject: Register,
    source: Register,
    ability: Register,
    duration: Register,
    mana_activation: bool,
) -> Option<(Option<ScheduleBoundaryKind>, Option<u32>, bool, bool)> {
    if let [operation, Operation::Return] = operations
        && action(
            operation,
            ActionKind::CreateDelayedTriggeredAbility,
            &[ability, subject, duration],
        )
    {
        return Some((None, None, false, true));
    }
    if let [
        Operation::AsTarget {
            out: source_target,
            input: source_input,
        },
        source_registration,
        Operation::Return,
    ] = operations
        && *source_input == source
        && action(
            source_registration,
            ActionKind::CreateDelayedTriggeredAbility,
            &[ability, *source_target, duration],
        )
    {
        return Some((None, None, true, false));
    }
    if let [
        Operation::AsTarget {
            out: source_target,
            input: source_input,
        },
        source_registration,
        target_registration,
        Operation::Return,
    ] = operations
        && *source_input == source
        && action(
            source_registration,
            ActionKind::CreateDelayedTriggeredAbility,
            &[ability, *source_target, duration],
        )
        && action(
            target_registration,
            ActionKind::CreateDelayedTriggeredAbility,
            &[ability, subject, duration],
        )
    {
        return Some((None, None, false, true));
    }
    let threshold = if let [
        Operation::Query {
            out: count,
            kind: QueryKind::AbilityActivationsThisTurn,
            inputs,
        },
        Operation::ConstInt { out: limit, value },
        Operation::CompareInt {
            out: met,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        rest @ ..,
    ] = operations
    {
        let value = u32::try_from(value.checked_add(i64::from(mana_activation))?)
            .ok()
            .filter(|value| *value > 0)?;
        if inputs.as_slice() != [source, ability]
            || source.value_type != ValueType::Object
            || count != left
            || limit != right
            || met.value_type != ValueType::Bool
        {
            return None;
        }
        operations = rest;
        Some((value, *met))
    } else {
        None
    };
    let [
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        scheduled,
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if boundary.value_type != ValueType::ScheduleBoundary {
        return None;
    }
    let scheduled = match (threshold, scheduled) {
        (
            Some((_, met)),
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
        ) if *condition == met && else_operations.is_empty() => {
            let [scheduled] = then_operations.as_slice() else {
                return None;
            };
            scheduled
        }
        (None, scheduled) => scheduled,
        _ => return None,
    };
    action(
        scheduled,
        ActionKind::ScheduleProgram,
        &[ability, *boundary],
    )
    .then_some((
        Some(*value),
        threshold.map(|(value, _)| value),
        false,
        false,
    ))
}

pub(super) fn action(operation: &Operation, kind: ActionKind, expected: &[Register]) -> bool {
    matches!(operation, Operation::ApplyAction {
        kind: actual, inputs, continuation_slot: None, item_bound: 1,
    } if *actual == kind && inputs == expected)
}

fn take<'a>(operations: &mut &'a [Operation]) -> Option<&'a Operation> {
    let (operation, rest) = operations.split_first()?;
    *operations = rest;
    Some(operation)
}
