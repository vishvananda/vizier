//! "Enters with counters" where the program itself counts them.
//!
//! The program reads the game as the permanent enters (rules 614.12 and
//! 614.13), then names the counter and the register that holds the number.

use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

use super::StaticOperation;
use crate::CounterKind;

/// The entering object, the source of the ability, its controller, the X of
/// the spell and the number of times the spell was kicked.
const PARAMETERS: [ValueType; 5] = [
    ValueType::Target,
    ValueType::Object,
    ValueType::Player,
    ValueType::Int,
    ValueType::Int,
];

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    if program.kind != ProgramKind::Replacement
        || !program.captures.is_empty()
        || !program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .eq(PARAMETERS)
    {
        return None;
    }
    let [
        count_operations @ ..,
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [incoming, counter, count] = inputs.as_slice() else {
        return None;
    };
    if Some(incoming) != program.parameters.first()
        || counter != out
        || count.value_type != ValueType::Int
        || !count_operations.iter().all(crate::reads_only)
    {
        return None;
    }
    Some(StaticOperation::EntersWithCountersByCount {
        counter: CounterKind::from_runtime_tag(*value)?,
        register: count.index,
    })
}
