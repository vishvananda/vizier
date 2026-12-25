//! Decode the controller's fixed life-gain replacements: more life by a
//! number, or a number of times as much.
use super::{StaticRestriction, StaticRestrictionError};
use vizier_rules::{Operation, RestrictionKind, ValueType};

pub(super) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let restriction = if *kind == RestrictionKind::IncreaseLifeGain {
        (*value >= 0).then_some(StaticRestriction::IncreaseLifeGain { amount: *value })
    } else if *kind == RestrictionKind::MultiplyLifeGain {
        (*value > 1).then_some(StaticRestriction::MultiplyLifeGain { factor: *value })
    } else {
        return None;
    };
    Some(
        restriction
            .filter(|_| inputs.as_slice() == [*out] && out.value_type == ValueType::Int)
            .ok_or(StaticRestrictionError),
    )
}
