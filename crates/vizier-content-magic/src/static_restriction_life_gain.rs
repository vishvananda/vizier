//! Decode the controller's fixed additive life-gain replacement.
use super::{StaticRestriction, StaticRestrictionError};
use vizier_rules::{Operation, RestrictionKind, ValueType};

pub(super) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::IncreaseLifeGain,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    Some(
        if inputs.as_slice() == [*out] && out.value_type == ValueType::Int && *value >= 0 {
            Ok(StaticRestriction::IncreaseLifeGain { amount: *value })
        } else {
            Err(StaticRestrictionError)
        },
    )
}
