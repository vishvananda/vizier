//! Canonical typed declaration of tribute (CR 702.104).
use crate::StaticOperation;
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

/// Reserved entry-history slot, separate from printed chosen numbers and riot.
pub const PAID_SLOT: u16 = u16::MAX - 1;
/// The opponent selection is independent of ordinary chosen-player abilities.
pub const OPPONENT_SLOT: u16 = u16::MAX - 1;

#[must_use]
pub fn program(amount: u32) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Tribute),
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: i64::from(amount),
            },
            Operation::ApplyAction {
                kind: ActionKind::Tribute,
                inputs: vec![incoming, count],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Require the entire replacement contract, including authority and suspension.
#[must_use]
pub fn decode(value: &Program) -> Option<StaticOperation> {
    let [Operation::ConstInt { value: amount, .. }, ..] = value.operations.as_slice() else {
        return None;
    };
    let amount = u32::try_from(*amount).ok()?;
    (*value == program(amount)).then_some(StaticOperation::Tribute { amount })
}
