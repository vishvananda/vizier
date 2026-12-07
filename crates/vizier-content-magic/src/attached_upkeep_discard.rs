use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, IntegerComparison,
    Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let attached = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let hand_size = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let has_cards = Register::new(4, ValueType::Bool);
    let options = Register::new(5, ValueType::DecisionOptionSet);
    let discard = Register::new(6, ValueType::Bool);
    let count = Register::new(7, ValueType::Int);
    let target = Register::new(9, ValueType::Target);
    let untapped = Register::new(10, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attached, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DiscardRandom),
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::PlayerDecision,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Query {
                out: hand_size,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: has_cards,
                left: hand_size,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: has_cards,
                then_operations: vec![
                    Operation::Select {
                        out: options,
                        selector: SelectorKind::BooleanOptions,
                        inputs: Vec::new(),
                        maximum: 2,
                    },
                    Operation::Choose {
                        out: discard,
                        player,
                        options,
                        kind: DecisionKind::Boolean,
                        continuation_slot: 0,
                        maximum: 1,
                    },
                    Operation::If {
                        condition: discard,
                        then_operations: vec![
                            Operation::ConstInt {
                                out: count,
                                value: 1,
                            },
                            Operation::ApplyAction {
                                kind: ActionKind::DiscardRandom,
                                inputs: vec![player, count],
                                continuation_slot: None,
                                item_bound: 1,
                            },
                            Operation::AsTarget {
                                out: target,
                                input: attached,
                            },
                            Operation::ConstBool {
                                out: untapped,
                                value: false,
                            },
                            Operation::ApplyAction {
                                kind: ActionKind::SetObjectTapped,
                                inputs: vec![target, untapped],
                                continuation_slot: None,
                                item_bound: 1,
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn matches(program: &Program) -> bool {
    *program == self::program()
}
