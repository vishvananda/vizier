use crate::EffectSpec;
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

pub(super) fn enters_tapped_program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::SetObjectTapped,
        )]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![incoming, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_tapped(effect: &EffectSpec) -> Program {
    match effect {
        EffectSpec::EntersTapped { unless } => match unless {
            Some(vizier_content_magic::EntryTapException::AnyPlayerLifeAtMost(threshold)) => {
                enters_tapped_unless_life_program(*threshold)
            }
            Some(vizier_content_magic::EntryTapException::OpponentsAtLeast(minimum)) => {
                vizier_content_magic::enters_tapped_unless_opponents_program(*minimum)
            }
            Some(vizier_content_magic::EntryTapException::ControlledPermanentThreshold(
                threshold,
            )) => vizier_content_magic::enters_tapped_unless_permanents_program(*threshold),
            None => enters_tapped_program(),
        },
        _ => unreachable!("entry tapped dispatcher only accepts entry tapped effects"),
    }
}

/// The condition is checked against the current game state immediately before
/// the incoming permanent's tapped state is fixed.
pub(super) fn enters_tapped_unless_life_program(threshold: i64) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let limit = Register::new(1, ValueType::Int);
    let exception = Register::new(2, ValueType::Bool);
    let tapped = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: limit,
                value: threshold,
            },
            Operation::Query {
                out: exception,
                kind: QueryKind::AnyPlayerLifeAtMost,
                inputs: vec![limit],
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::If {
                condition: exception,
                then_operations: Vec::new(),
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![incoming, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}
