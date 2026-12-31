//! Typed programs for consumers of the controlled-permanent color set.
use crate::CharacteristicCount;
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn mana() -> Program {
    crate::craft::counted_colors_mana(CharacteristicCount::SourceControllerColor)
}

#[must_use]
pub fn monocolored_mana() -> Program {
    crate::craft::counted_colors_mana(CharacteristicCount::SourceControllerMonocolor)
}

#[must_use]
pub fn draw() -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: vec![],
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DrawProposal]),
        operations: vec![
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledPermanentColorCount,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "vivid_tests.rs"]
pub(crate) mod tests;
