//! An announced X retained by the exact targeted pump-and-schedule producer is public.
use crate::state::TypedValue;
use vizier_rules::{
    ActionKind, CaptureKind, Operation, Program, ProgramKind, ScheduleBoundaryKind, ValueType,
};

pub(super) fn boundary<O, C>(
    program: &Program,
    values: &[TypedValue<O, C>],
) -> Option<ScheduleBoundaryKind> {
    let [
        TypedValue::Object(_),
        TypedValue::Integer(x),
        TypedValue::Integer(zero),
    ] = values
    else {
        return None;
    };
    if x.get() < 0 || zero.get() != 0 || program.kind != ProgramKind::Resolution {
        return None;
    }
    let [target, ability, chosen_x] = program.parameters.as_slice() else {
        return None;
    };
    if target.value_type != ValueType::Target
        || ability.value_type != ValueType::Ability
        || chosen_x.value_type != ValueType::Int
    {
        return None;
    }
    let [target_capture, x_capture, zero_capture] = program.captures.as_slice() else {
        return None;
    };
    if (
        target_capture.tag,
        target_capture.kind,
        target_capture.value_type,
    ) != (0, CaptureKind::LockedTarget, ValueType::Target)
        || (x_capture.tag, x_capture.kind, x_capture.value_type)
            != (1, CaptureKind::ChosenValue, ValueType::Int)
        || (zero_capture.tag, zero_capture.kind, zero_capture.value_type)
            != (2, CaptureKind::ChosenValue, ValueType::Int)
    {
        return None;
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: zero_register,
            value: 0,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_x,
        },
        Operation::Capture {
            capture_tag: 2,
            value: captured_zero,
        },
        Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: pump_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstScheduleBoundary {
            out: scheduled_boundary,
            value: boundary,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: schedule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (validated == target
        && captured_target == target
        && captured_x == chosen_x
        && captured_zero == zero_register
        && zero_register.value_type == ValueType::Int
        && duration.value_type == ValueType::Duration
        && scheduled_boundary.value_type == ValueType::ScheduleBoundary
        && pump_inputs.as_slice() == [*ability, *duration]
        && schedule_inputs.as_slice() == [*ability, *scheduled_boundary])
    .then_some(*boundary)
}
