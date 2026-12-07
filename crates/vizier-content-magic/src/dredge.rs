//! Strict decoding of the graveyard draw-replacement contract.
use vizier_rules::{Operation, Program, ProgramKind, Register, RestrictionKind, ValueType};

pub(crate) fn decode(program: &Program) -> Option<u32> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::Dredge,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && program.required_capabilities.is_empty()
        && *out == Register::new(0, ValueType::Int)
        && inputs.as_slice() == [*out])
    .then(|| u32::try_from(*value).ok())
    .flatten()
}
