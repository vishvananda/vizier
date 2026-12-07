//! A pump's captured numeric value is constant, or scaled by its selected count.
use vizier_rules::{Operation, Register};

pub(super) fn constant(
    operations: &[Operation],
    register: Register,
    count: Option<Register>,
) -> Option<i64> {
    let register = if let Some(count) = count {
        operations.iter().find_map(|op| match op {
            Operation::CheckedMultiply { out, left, right }
                if *out == register && *right == count =>
            {
                Some(*left)
            }
            _ => None,
        })?
    } else {
        register
    };
    operations.iter().find_map(|op| match op {
        Operation::ConstInt { out, value } if *out == register => Some(*value),
        _ => None,
    })
}
