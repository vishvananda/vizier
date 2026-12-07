//! Distinct-power queries must observe prior reducer-staged instructions.
use vizier_rules::{Operation, Program, QueryKind};

pub(super) fn requires_staging(program: &Program) -> bool {
    let mut pending = vec![program.operations.as_slice()];
    while let Some(operations) = pending.pop() {
        for operation in operations {
            match operation {
                Operation::Query {
                    kind: QueryKind::ControlledCreatureDistinctPowerCount,
                    ..
                } => return true,
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    pending.push(then_operations);
                    pending.push(else_operations);
                }
                Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. }
                | Operation::ProposeZoneMoveThen { operations, .. } => pending.push(operations),
                _ => {}
            }
        }
    }
    false
}
