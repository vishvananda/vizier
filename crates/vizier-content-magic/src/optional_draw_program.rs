//! The compact, typed optional-draw instruction shared by rendering and recipients.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, Operation, Program, ProgramKind, ValueType,
};

/// Decode a fixed optional draw, optionally binding its player to the trigger controller.
#[must_use]
pub fn count(program: &Program) -> Option<u16> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::TriggerResolution
        || player.value_type != ValueType::Player
        || program.required_capabilities
            != BTreeSet::from([
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::MayDrawCards),
            ])
    {
        return None;
    }
    let operations = match (program.captures.as_slice(), program.operations.as_slice()) {
        ([], operations) => operations,
        ([capture], [Operation::Capture { capture_tag, value }, tail @ ..])
            if capture.kind == CaptureKind::ControllerAtCreation
                && capture.value_type == ValueType::Player
                && capture.tag == *capture_tag
                && value == player =>
        {
            tail
        }
        _ => return None,
    };
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ApplyAction {
            kind: ActionKind::MayDrawCards,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let count = u16::try_from(*value).ok()?;
    (amount.value_type == ValueType::Int
        && inputs.as_slice() == [*player, *amount]
        && *item_bound == count)
        .then_some(count)
}
