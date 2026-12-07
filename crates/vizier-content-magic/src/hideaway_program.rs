//! One decoder for Hideaway's executable mode, controller and bounded count.
use vizier_rules::{ActionKind, HideawayProcedureKind, Operation, Program, ProgramKind, ValueType};

/// Decode only the complete canonical procedure, with no captured event input.
#[must_use]
pub fn decode_hideaway(program: &Program) -> Option<(HideawayProcedureKind, u16)> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: mode,
            value: mode_tag,
        },
        Operation::ConstInt {
            out: count,
            value: amount,
        },
        Operation::ApplyAction {
            kind: ActionKind::Hideaway,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let amount = u16::try_from(*amount).ok()?;
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || mode.value_type != ValueType::Int
        || count.value_type != ValueType::Int
        || inputs.as_slice() != [*player, *mode, *count]
        || amount.max(1) != *item_bound
    {
        return None;
    }
    let kind = u8::try_from(*mode_tag)
        .ok()
        .and_then(HideawayProcedureKind::from_tag)?;
    match kind {
        HideawayProcedureKind::Inspect => Some((kind, amount)),
        HideawayProcedureKind::ReturnToHand => (amount == 0).then_some((kind, amount)),
    }
}
