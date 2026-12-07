//! One source-power token batch with a delayed instruction on its exact identities.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, Register,
    ScheduleBoundaryKind, ValueType,
};

#[must_use]
pub fn source_power_batch(boundary: ScheduleBoundaryKind) -> Program {
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let source = Register::new(3, ValueType::Object);
    let ability = Register::new(4, ValueType::Ability);
    let timing = Register::new(5, ValueType::ScheduleBoundary);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![definition, controller, source, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreationBatchWithDelayedEffect),
        ]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::ConstScheduleBoundary {
                out: timing,
                value: boundary,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreationBatchWithDelayedEffect,
                inputs: vec![definition, controller, count, ability, timing],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

/// Create a bounded fixed-size batch and bind a delayed instruction to the
/// identities actually created. Callers must separately represent any
/// continuous effects applied to those tokens.
#[must_use]
pub fn fixed_batch(count: i64, boundary: ScheduleBoundaryKind) -> Option<Program> {
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count) {
        return None;
    }
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let quantity = Register::new(2, ValueType::Int);
    let ability = Register::new(3, ValueType::Ability);
    let timing = Register::new(4, ValueType::ScheduleBoundary);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![definition, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::CreationBatchWithDelayedEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: quantity,
                value: count,
            },
            Operation::ConstScheduleBoundary {
                out: timing,
                value: boundary,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreationBatchWithDelayedEffect,
                inputs: vec![definition, controller, quantity, ability, timing],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_token_batch_binds_delayed_instruction_and_rejects_out_of_range() {
        let boundary = ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End);
        let program = fixed_batch(2, boundary).unwrap();
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { value: 2, .. },
            Operation::ConstScheduleBoundary { value, .. },
            Operation::ApplyAction { kind: ActionKind::CreationBatchWithDelayedEffect, .. },
            Operation::Return,
        ] if *value == boundary));
        assert!(fixed_batch(-1, boundary).is_none());
        assert!(fixed_batch(0, boundary).is_none());
        assert!(
            fixed_batch(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1, boundary).is_none()
        );
    }
}
