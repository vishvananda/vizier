use super::super::token::RulesTextErrorKind;
use crate::CounterKind;
use vizier_rules::{Operation, Program, QueryKind, Register};

pub(super) fn decode(
    program: &Program,
    amount: Register,
) -> Result<Option<CounterKind>, RulesTextErrorKind> {
    let Some(Operation::Query { inputs, .. }) = program.operations.iter().find(|operation| {
        matches!(operation, Operation::Query { out, kind: QueryKind::ControlledCreaturesWithCounterCount, .. } if *out == amount)
    }) else { return Ok(None); };
    let [player, counter] = inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counter-qualified draw inputs",
        ));
    };
    if program.parameters.as_slice() != [*player] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counter-qualified draw controller",
        ));
    }
    let Some(Operation::ConstInt { value, .. }) = program
        .operations
        .iter()
        .find(|operation| matches!(operation, Operation::ConstInt { out, .. } if out == counter))
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counter-qualified draw counter",
        ));
    };
    CounterKind::from_runtime_tag(*value)
        .map(Some)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter-qualified draw counter tag",
        ))
}
