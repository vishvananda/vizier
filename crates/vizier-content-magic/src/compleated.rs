//! CR 702.150: a planeswalker enters with two loyalty counters less for each
//! Phyrexian mana symbol of its cost that its caster paid with life.
use crate::StaticOperation;
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

/// The loyalty that each symbol paid with life takes away.
pub const LOYALTY_PER_SYMBOL: i64 = 2;

/// The declaration of the ability. The entry of the permanent reads it.
#[must_use]
pub fn program() -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![Register::new(0, ValueType::Target)],
        captures: Vec::new(),
        required_capabilities: [].into(),
        operations: vec![
            Operation::ConstInt {
                out: Register::new(1, ValueType::Int),
                value: LOYALTY_PER_SYMBOL,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode(candidate: &Program) -> Option<StaticOperation> {
    (candidate == &program()).then_some(StaticOperation::Compleated)
}
