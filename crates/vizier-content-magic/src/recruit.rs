//! Canonical typed Recruit envelope, used by lowering, rendering and continuation admission.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};
#[must_use]
pub fn recruit_program(kind: ProgramKind) -> Option<Program> {
    if !matches!(
        kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return None;
    }
    let token = Register::new(0, ValueType::Definition);
    let player = Register::new(1, ValueType::Player);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![token, player],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::Recruit),
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CreateTokenProposal,
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Recruit,
                inputs: vec![token, player],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
