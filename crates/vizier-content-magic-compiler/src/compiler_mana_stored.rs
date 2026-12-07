//! Typed reads of previously recorded mana kinds share the ordinary resource action.
use crate::ManaKindSource;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

pub(crate) fn lower(source: ManaKindSource) -> Program {
    match source {
        ManaKindSource::NotedInteger(slot) => noted_mana_kind_program(slot),
        ManaKindSource::ChosenColor => super::chosen_color::lower(),
    }
}

fn noted_mana_kind_program(slot: u16) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let slot_register = Register::new(2, ValueType::Int);
    let default = Register::new(3, ValueType::Int);
    let kind = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(slot),
            },
            Operation::ConstInt {
                out: default,
                value: -1,
            },
            Operation::Query {
                out: kind,
                kind: QueryKind::ObjectStoredInteger,
                inputs: vec![source, slot_register, default],
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
