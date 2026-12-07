//! Guards a source-relative power threshold using the current object state.

use crate::EffectCondition;
use vizier_rules::{IntegerComparison, Operation, QueryKind, Register, ValueType};

pub(crate) fn operations(
    condition: &EffectCondition,
    source: Register,
    holds: Register,
    index: usize,
) -> Option<Vec<Operation>> {
    let EffectCondition::SourcePowerAtLeast(minimum) = condition else {
        return None;
    };
    let offset = u16::try_from(index.checked_mul(2)?)
        .ok()?
        .checked_add(720)?;
    let power = Register::new(offset, ValueType::Int);
    let threshold = Register::new(offset.checked_add(1)?, ValueType::Int);
    Some(vec![
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: vec![source],
        },
        Operation::ConstInt {
            out: threshold,
            value: *minimum,
        },
        Operation::CompareInt {
            out: holds,
            left: power,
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

    pub(crate) fn guards_against_the_current_source_power() {
        let source = Register::new(1, ValueType::Object);
        let holds = Register::new(2, ValueType::Bool);
        let operations = operations(&EffectCondition::SourcePowerAtLeast(10), source, holds, 0)
            .expect("source power condition");
        assert!(matches!(
            operations.as_slice(),
            [
                Operation::Query {
                    out: power,
                    kind: QueryKind::ObjectPower,
                    inputs,
                },
                Operation::ConstInt { value: 10, .. },
                Operation::CompareInt {
                    left,
                    right,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                    ..
                },
                Operation::If { .. }
            ] if inputs == &[source] && left == power && right != power
        ));
    }
}
