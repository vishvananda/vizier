//! Compile the current-turn creature-death trigger condition.

use vizier_rules::{IntegerComparison, Operation, QueryKind, Register, ValueType};

pub(crate) fn operations(
    index: usize,
    condition_count: usize,
    holds: Register,
) -> Option<Vec<Operation>> {
    let count = Register::new(
        u16::try_from(index.checked_add(condition_count)?.checked_add(2)?).ok()?,
        ValueType::Int,
    );
    let zero = Register::new(
        u16::try_from(
            index
                .checked_add(condition_count.checked_mul(2)?)?
                .checked_add(2)?,
        )
        .ok()?,
        ValueType::Int,
    );
    Some(vec![
        Operation::Query {
            out: count,
            kind: QueryKind::CreaturesDiedThisTurn,
            inputs: Vec::new(),
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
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
    use vizier_rules::{Operation, QueryKind, Register, ValueType};

    pub(crate) fn builds_a_fail_fast_creature_death_count_guard() {
        let holds = Register::new(2, ValueType::Bool);
        let operations = operations(0, 1, holds).expect("condition operations");
        assert!(matches!(
            operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::CreaturesDiedThisTurn,
                    ..
                },
                Operation::ConstInt { value: 0, .. },
                Operation::CompareInt { .. },
                Operation::If { condition, .. }
            ] if *condition == holds
        ));
    }
}
