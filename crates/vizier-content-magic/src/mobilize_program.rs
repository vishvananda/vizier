//! Typed attacking-token creation and its exact-incarnation sacrifice payload.
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn program(count: i64) -> Program {
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let quantity = Register::new(3, ValueType::Int);
    let boundary = Register::new(4, ValueType::ScheduleBoundary);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![definition, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::AttackingTokenBatchWithDelayedSacrifice),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: quantity,
                value: count,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            },
            Operation::ApplyAction {
                kind: ActionKind::AttackingTokenBatchWithDelayedSacrifice,
                inputs: vec![definition, controller, quantity, ability, boundary],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn sacrifice_program() -> Program {
    let objects = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let object = Register::new(2, ValueType::Object);
    let current = Register::new(3, ValueType::Object);
    let target = Register::new(4, ValueType::Target);
    let eligible = Register::new(5, ValueType::ObjectSet);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::Select {
                out: eligible,
                selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![objects, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: eligible,
                item: object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: current,
                        kind: vizier_rules::QueryKind::CurrentObject,
                        inputs: vec![object],
                    },
                    Operation::AsTarget {
                        out: target,
                        input: current,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::SacrificeObject,
                        inputs: vec![target],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}
