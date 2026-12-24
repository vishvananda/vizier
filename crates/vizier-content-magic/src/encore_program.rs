//! One token copy for each opponent, which must attack that player this turn,
//! and one delayed sacrifice of exactly those tokens (rule 702.141a).
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let ability = Register::new(2, ValueType::Ability);
    let boundary = Register::new(3, ValueType::ScheduleBoundary);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, definition, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::CreateCopiesForEachOpponent),
        ]),
        operations: vec![
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateCopiesForEachOpponent,
                inputs: vec![source, definition, ability, boundary],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
