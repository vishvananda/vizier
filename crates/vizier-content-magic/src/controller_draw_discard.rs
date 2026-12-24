//! The controller can accept the entire draw and discard before any cards
//! are drawn. The existing action owns the later hand decision.
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    ValueType,
};

/// Check the complete action before admitting a second decision. The caller
/// must establish the untargeted trigger binding of the player parameter.
#[must_use]
pub fn is_program(program: &Program) -> bool {
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    // On combat damage and other events which supply a different player,
    // the trigger frame explicitly binds the controller before the action.
    let operations = match (program.captures.as_slice(), program.operations.as_slice()) {
        ([], operations) => operations,
        (
            [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::ControllerAtCreation,
                    value_type: ValueType::Player,
                },
            ],
            [
                Operation::Capture {
                    capture_tag: 0,
                    value,
                },
                rest @ ..,
            ],
        ) if program.kind == ProgramKind::TriggerResolution && value == player => rest,
        _ => return false,
    };
    let [
        Operation::ConstInt {
            out: draw,
            value: drawn,
        },
        Operation::ConstInt {
            out: discard,
            value: discarded,
        },
        Operation::ConstBool {
            out: restriction,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::DrawThenDiscardChosen,
            inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    let count = 1..=i64::from(MAXIMUM_BOUNDED_ITEMS);
    player.value_type == ValueType::Player
        && count.contains(drawn)
        && count.contains(discarded)
        && inputs.as_slice() == [*player, *draw, *discard, *restriction]
}
