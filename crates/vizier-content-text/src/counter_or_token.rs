//! Shared control flow for a counters-or-token effect, using ordinary proposals.
use vizier_rules::{DecisionKind, OperationIr, ProposalKind, Register, SelectorKind, ValueType};

/// Game hooks bind the exact subject, its controller and whether counters can
/// be offered. In particular a different incarnation is never an available subject.
#[derive(Debug, Clone, Copy)]
pub struct Bindings {
    pub subject: Register,
    pub controller: Register,
    pub token: Register,
    pub available: Register,
}

/// Scratch registers start at `first_register`; the enclosing program declares
/// selection, decision, counter and creation capabilities and continuation slot 0.
#[must_use]
pub fn operations<Q, A, C>(
    bindings: Bindings,
    first_register: u16,
    counter_tag: i64,
    amount: u16,
) -> Vec<OperationIr<Q, A, C>> {
    if amount == 0 {
        return Vec::new();
    }
    let count = Register::new(first_register, ValueType::Int);
    let one = Register::new(first_register + 1, ValueType::Int);
    let counter = Register::new(first_register + 2, ValueType::Int);
    let options = Register::new(first_register + 3, ValueType::DecisionOptionSet);
    let answer = Register::new(first_register + 4, ValueType::Bool);
    let create = || OperationIr::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs: vec![bindings.token, bindings.controller, one],
    };
    vec![
        OperationIr::ConstInt {
            out: count,
            value: i64::from(amount),
        },
        OperationIr::ConstInt { out: one, value: 1 },
        OperationIr::ConstInt {
            out: counter,
            value: counter_tag,
        },
        OperationIr::If {
            condition: bindings.available,
            then_operations: vec![
                OperationIr::Select {
                    out: options,
                    selector: SelectorKind::BooleanOptions,
                    inputs: Vec::new(),
                    maximum: 2,
                },
                OperationIr::Choose {
                    out: answer,
                    player: bindings.controller,
                    options,
                    kind: DecisionKind::Boolean,
                    continuation_slot: 0,
                    maximum: 1,
                },
                OperationIr::If {
                    condition: answer,
                    then_operations: vec![OperationIr::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        inputs: vec![bindings.subject, counter, count],
                    }],
                    else_operations: vec![create()],
                },
            ],
            else_operations: vec![create()],
        },
    ]
}
