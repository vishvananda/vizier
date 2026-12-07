use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

use super::{CounterKind, StaticOperation};

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [incoming, chosen_x] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: options,
            value: options_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: _,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::Replacement
        || !program.captures.is_empty()
        || incoming.value_type != ValueType::Target
        || chosen_x.value_type != ValueType::Int
        || options.value_type != ValueType::Int
        || inputs.as_slice() != [*incoming, *options, *chosen_x]
    {
        return None;
    }
    let counters = CounterKind::from_runtime_choice_tag(*options_value)?;
    Some(StaticOperation::EntersExilesCreatureCardsWithVariableCounters { counters })
}
