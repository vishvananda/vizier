//! A color-layer contribution that reads the result of a mana production.

use crate::{StaticOperation, decode_static_operation};
use vizier_rules::{
    ActionKind, DurationKind, LIVE_SOURCE_OBJECT_TARGET_SPEC, Operation, Program, ProgramKind,
    RESOURCE_VALIDATION_NONE, ValueType,
};

/// The capture receiving the color after production replacements. Check both
/// sides of the binding: the same resource register supplies the addition
/// and the captured value, and the contribution sets the live source's color.
#[must_use]
pub fn mana_color_capture(program: &Program, contribution: &Program) -> Option<u16> {
    let [player, source, kind, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec: LIVE_SOURCE_OBJECT_TARGET_SPEC,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ConstInt {
            out: validation,
            value: RESOURCE_VALIDATION_NONE,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs: add,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag: affected,
            value: object,
        },
        Operation::Capture {
            capture_tag: color,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: create,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let StaticOperation::SetCapturedColor {
        target_capture,
        color_capture,
    } = decode_static_operation(contribution).ok()?
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && player.value_type == ValueType::Player
        && source.value_type == ValueType::Target
        && kind.value_type == ValueType::Int
        && ability.value_type == ValueType::Ability
        && target == source
        && *value > 0
        && add.as_slice() == [*player, *kind, *amount, *validation]
        && object == source
        && captured == kind
        && create.as_slice() == [*ability, *duration]
        && program.captures == contribution.captures
        && target_capture == *affected
        && color_capture == *color)
        .then_some(color_capture)
}
