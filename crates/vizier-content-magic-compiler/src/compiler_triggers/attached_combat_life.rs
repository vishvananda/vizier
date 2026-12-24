//! The damaging enchanted incarnation remains the subject during resolution.
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::ControllerQuery,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: player,
                kind: QueryKind::Controller,
                inputs: vec![subject],
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "attached_combat_life_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::enchanted_combat_double_life_roundtrips();
}
