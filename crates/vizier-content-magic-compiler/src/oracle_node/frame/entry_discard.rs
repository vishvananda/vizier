//! A targeted player discards one card per payment on the entering spell.
//! The trigger supplies the count once, including zero (rules 603.3d,
//! 701.9b and 702.33c). The hand choice belongs to that player.
use vizier_rules::{ActionKind, Operation, Program, Register, ValueType};

pub(in crate::oracle_node) fn bound(program: &Program, count: Register) -> bool {
    let [
        Operation::ValidateTarget { target, .. },
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    target.value_type == ValueType::Player
        && count.value_type == ValueType::Int
        && program.parameters.contains(&count)
        && inputs.as_slice() == [*target, *target, count]
}
