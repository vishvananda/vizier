//! Canonical conditional discard and draw shape, shared by compiler and source-blind renderer.
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};
#[must_use]
pub fn discard_followup_program(count: u16, kind: ProgramKind) -> Option<Program> {
    if count == 0
        || !matches!(
            kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
    {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let size = Register::new(1, ValueType::Int);
    let zero = Register::new(2, ValueType::Int);
    let has_card = Register::new(3, ValueType::Bool);
    let draw = Register::new(4, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DiscardChosen),
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: size,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: has_card,
                left: size,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: has_card,
                then_operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::DiscardChosen,
                        inputs: vec![player, player],
                        continuation_slot: Some(0),
                        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    },
                    Operation::ConstInt {
                        out: draw,
                        value: i64::from(count),
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![player, draw],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}

#[must_use]
pub fn decode_discard_followup(program: &Program) -> Option<u16> {
    let Operation::If {
        then_operations, ..
    } = program.operations.get(3)?
    else {
        return None;
    };
    let Operation::ConstInt { value, .. } = then_operations.get(1)? else {
        return None;
    };
    let count = u16::try_from(*value).ok()?;
    (discard_followup_program(count, program.kind).as_ref() == Some(program)).then_some(count)
}
