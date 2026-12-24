//! Decoding of `RestrictionKind::ReplaceDraw`: a body that happens in place of
//! a player's draw (rules 121.6 and 614.11).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{DrawRule, Operation, RestrictionKind, ValueType};

use crate::{StaticRestriction, StaticRestrictionError};

/// The draw rule that the operations of a program state. `None` is a program
/// without this restriction. An error is a malformed program with it.
pub(crate) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::EmitRestriction {
            kind: RestrictionKind::ReplaceDraw,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    Some(
        rule(constants, inputs)
            .map(|rule| StaticRestriction::DrawRule(Box::new(rule)))
            .ok_or(StaticRestrictionError),
    )
}

/// Each operand is one constant, in the order of the constants.
fn rule(constants: &[Operation], inputs: &[vizier_rules::Register]) -> Option<DrawRule> {
    if constants.len() != inputs.len() {
        return None;
    }
    let operands = constants
        .iter()
        .zip(inputs)
        .map(|(constant, input)| {
            let Operation::ConstInt { out, value } = constant else {
                return None;
            };
            (out == input && out.value_type == ValueType::Int).then_some(*value)
        })
        .collect::<Option<Vec<_>>>()?;
    DrawRule::from_operands(&operands)
}
