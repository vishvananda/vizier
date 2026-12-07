//! A mandatory binary decision at resolution, followed by its selected branch.
use vizier_rules::{DecisionKind, OperationIr, Register, SelectorKind, ValueType};

#[must_use]
pub fn operations<Q, A, C>(
    player: Register,
    first_register: u16,
    continuation_slot: u16,
    alternatives: [Vec<OperationIr<Q, A, C>>; 2],
) -> Vec<OperationIr<Q, A, C>> {
    let options = Register::new(first_register, ValueType::DecisionOptionSet);
    let answer = Register::new(first_register + 1, ValueType::Bool);
    let [then_operations, else_operations] = alternatives;
    vec![
        OperationIr::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: Vec::new(),
            maximum: 2,
        },
        OperationIr::Choose {
            out: answer,
            player,
            options,
            kind: DecisionKind::Boolean,
            continuation_slot,
            maximum: 1,
        },
        OperationIr::If {
            condition: answer,
            then_operations,
            else_operations,
        },
    ]
}
