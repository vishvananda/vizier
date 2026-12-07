//! Trigger guards over the current ability controller's hand size.

use crate::EffectCondition;
use vizier_rules::{IntegerComparison, Operation, QueryKind, Register, ValueType};

pub(crate) fn operations(
    condition: &EffectCondition,
    controller: Register,
    holds: Register,
    index: usize,
) -> Option<Vec<Operation>> {
    let EffectCondition::SourceControllerHandSizeAtLeast(minimum) = condition else {
        return None;
    };
    let offset = u16::try_from(index.checked_mul(2)?)
        .ok()?
        .checked_add(600)?;
    let count = Register::new(offset, ValueType::Int);
    let threshold = Register::new(offset.checked_add(1)?, ValueType::Int);
    Some(vec![
        Operation::Query {
            out: count,
            kind: QueryKind::PlayerHandSize,
            inputs: vec![controller],
        },
        Operation::ConstInt {
            out: threshold,
            value: i64::from(*minimum),
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: threshold,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition: holds,
            then_operations: Vec::new(),
            else_operations: vec![Operation::Fail { code: 1 }],
        },
    ])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::operations;
    use crate::EffectCondition;
    use vizier_rules::{IntegerComparison, Operation, QueryKind, Register, ValueType};

    pub(crate) fn guards_at_least_the_requested_hand_size() {
        let controller = Register::new(1, ValueType::Player);
        let holds = Register::new(2, ValueType::Bool);
        let operations = operations(
            &EffectCondition::SourceControllerHandSizeAtLeast(10),
            controller,
            holds,
            0,
        )
        .expect("hand size condition");
        assert!(matches!(
            operations.as_slice(),
            [
                Operation::Query {
                    out,
                    kind: QueryKind::PlayerHandSize,
                    inputs,
                },
                Operation::ConstInt {
                    value: 10,
                    ..
                },
                Operation::CompareInt {
                    left,
                    right,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                    ..
                },
                Operation::If { .. }
            ] if inputs == &[controller] && left == out && right != out
        ));
    }
}
