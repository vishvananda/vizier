//! Teamwork is an optional total-power tapping cost on the source spell.
use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind, ValueType};

#[must_use]
pub fn decode_teamwork(program: &Program) -> Option<u16> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::Teamwork,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if out.value_type != ValueType::Int || inputs.as_slice() != [*out] {
        return None;
    }
    u16::try_from(*value).ok()
}
