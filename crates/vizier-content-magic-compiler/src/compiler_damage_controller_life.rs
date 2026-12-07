//! The controller of a damage source is read when its trigger resolves.
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};
pub(super) fn program(recipient: crate::TriggerPlayer) -> Program {
    if recipient != crate::TriggerPlayer::SubjectController {
        return crate::compiler_effects::captured_player_amount_effect_trigger(
            ProposalKind::LifeChange,
        );
    }
    let source = Register::new(0, ValueType::Object);
    let amount = Register::new(1, ValueType::Int);
    let player = Register::new(2, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: player,
                kind: QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}
