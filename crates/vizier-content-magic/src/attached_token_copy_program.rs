//! Copy the resolution-time attachment, using the Aura's last known information.
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let object = Register::new(4, ValueType::Object);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, definition, controller],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Query {
                out: object,
                kind: QueryKind::AttachedObject,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs: vec![object, definition, controller, count],
            },
            Operation::Return,
        ],
    }
}
