use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let chosen_x = Register::new(1, ValueType::Int);
    let counter_options = Register::new(2, ValueType::Int);
    let counter_options_value = crate::CounterKind::runtime_choice_tag(&[
        crate::CounterKind::PlusTwoPlusZero,
        crate::CounterKind::PlusOnePlusOne,
        crate::CounterKind::PlusZeroPlusTwo,
    ])
    .expect("three distinct entry counter options");
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming, chosen_x],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PutEntryCounters,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: counter_options,
                value: counter_options_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                inputs: vec![incoming, counter_options, chosen_x],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
