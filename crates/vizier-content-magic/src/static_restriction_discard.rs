//! Decode the rule of a card that enters instead of being discarded.
use super::{StaticRestriction, StaticRestrictionError};
use vizier_rules::{Operation, RestrictionKind, ValueType};

pub(super) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt {
            out: first,
            value: amount,
        },
        Operation::ConstInt {
            out: second,
            value: counter,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::OpponentDiscardToBattlefield,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let exact = inputs.as_slice() == [*first, *second]
        && first.value_type == ValueType::Int
        && second.value_type == ValueType::Int
        && *amount >= 0;
    Some(
        exact
            .then_some(StaticRestriction::OpponentDiscardToBattlefield {
                amount: *amount,
                counter: *counter,
            })
            .ok_or(StaticRestrictionError),
    )
}
