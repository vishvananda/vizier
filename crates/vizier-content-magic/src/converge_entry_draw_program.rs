//! Bound entry draw with discard guarded by the actual draw observation.
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(discard_count: i64) -> Program {
    let player = Register::new(0, ValueType::Player);
    let predecessor = Register::new(1, ValueType::Object);
    let count = Register::new(2, ValueType::Int);
    let before = Register::new(3, ValueType::Int);
    let after = Register::new(4, ValueType::Int);
    let drew = Register::new(5, ValueType::Bool);
    let discard = Register::new(6, ValueType::Int);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, predecessor],
        captures: vec![],
        required_capabilities: [
            Capability::DrawProposal,
            Capability::DiscardProposal,
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectCastingManaColors,
                inputs: vec![predecessor],
            },
            Operation::Query {
                out: before,
                kind: QueryKind::PlayerCardsDrawnThisTurn,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
            Operation::Query {
                out: after,
                kind: QueryKind::PlayerCardsDrawnThisTurn,
                inputs: vec![player],
            },
            Operation::CompareInt {
                out: drew,
                comparison: IntegerComparison::GreaterThan,
                left: after,
                right: before,
            },
            Operation::If {
                condition: drew,
                then_operations: vec![
                    Operation::ConstInt {
                        out: discard,
                        value: discard_count,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::TargetHandDiscardByChooser,
                        inputs: vec![player, player, discard],
                        continuation_slot: Some(0),
                        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    },
                ],
                else_operations: vec![],
            },
            Operation::Return,
        ],
    };
    program.captures.push(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::ControllerAtCreation,
        value_type: ValueType::Player,
    });
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: 0,
            value: player,
        },
    );
    program
}
