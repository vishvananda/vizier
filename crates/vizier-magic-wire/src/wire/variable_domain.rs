//! Shared wire representation for a contiguous or explicitly enumerated variable domain.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind, required};
use crate::{
    PendingVariable,
    state::{GameInt, VariableId},
};
use vizier_protocol::vizier::mtg::v2 as wire;

pub(super) fn encode_variable_range(value: &PendingVariable) -> wire::VariableRange {
    wire::VariableRange {
        variable: Some(wire::VariableId { value: value.id.0 }),
        minimum: value.minimum.get(),
        maximum: value.maximum.get(),
        allowed_values: encode_values(value),
    }
}

pub(super) fn encode_values(value: &PendingVariable) -> Vec<i64> {
    value
        .allowed_values
        .iter()
        .map(|number| number.get())
        .collect()
}

pub(super) fn decode_variable_range(
    value: wire::VariableRange,
) -> Result<PendingVariable, WireError> {
    decode_domain(
        required(value.variable, "variable_range.variable")?.value,
        value.minimum,
        value.maximum,
        value.allowed_values,
    )
}

pub(super) fn decode_domain(
    id: u32,
    minimum: i64,
    maximum: i64,
    allowed_values: Vec<i64>,
) -> Result<PendingVariable, WireError> {
    let variable = PendingVariable {
        id: VariableId(id),
        minimum: GameInt::new(minimum),
        maximum: GameInt::new(maximum),
        allowed_values: allowed_values.into_iter().map(GameInt::new).collect(),
    };
    if minimum < 0 || !variable.valid_domain() {
        return Err(WireError::new(WireErrorKind::OutOfRange, "variable_range"));
    }
    Ok(variable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_variable_domain_round_trips_and_rejects_bad_bounds() {
        let variable = decode_domain(0, 1, 3, vec![1, 3]).unwrap();
        assert!(variable.contains(GameInt::new(1)));
        assert!(!variable.contains(GameInt::new(2)));
        assert!(variable.contains(GameInt::new(3)));
        assert_eq!(
            decode_variable_range(encode_variable_range(&variable)).unwrap(),
            variable
        );
        for values in [vec![1, 2], vec![1, 3, 3], vec![3, 1]] {
            assert!(decode_domain(0, 1, 3, values).is_err());
        }
    }
}
