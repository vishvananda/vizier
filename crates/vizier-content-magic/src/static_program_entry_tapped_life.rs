use vizier_rules::{ActionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

use super::StaticOperation;

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [incoming] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: limit,
            value: threshold,
        },
        Operation::Query {
            out: exception,
            kind: QueryKind::AnyPlayerLifeAtMost,
            inputs: query_inputs,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Replacement
        && program.captures.is_empty()
        && incoming.value_type == ValueType::Target
        && limit.value_type == ValueType::Int
        && exception.value_type == ValueType::Bool
        && tapped.value_type == ValueType::Bool
        && query_inputs.as_slice() == [*limit]
        && condition == exception
        && then_operations.is_empty()
        && action_inputs.as_slice() == [*incoming, *tapped])
    .then_some(StaticOperation::EntersTappedUnlessAnyPlayerLifeAtMost {
        threshold: *threshold,
    })
}
