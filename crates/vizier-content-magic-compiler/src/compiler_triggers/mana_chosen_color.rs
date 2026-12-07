use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

pub(crate) fn lower(amount_value: u32) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let color = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations: vec![
            Operation::Query {
                out: color,
                kind: QueryKind::ObjectChosenColor,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(amount_value),
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, color, amount],
                continuation_slot: None,
                item_bound: u16::try_from(amount_value).unwrap_or(u16::MAX),
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "mana_chosen_color_tests.rs"]
pub(crate) mod tests;
