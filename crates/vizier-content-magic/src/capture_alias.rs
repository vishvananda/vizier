//! Prove that conditional characteristic parts share a single parameter target.
use vizier_rules::{Operation, Program, Register, ValueType};

pub(crate) fn same_target(program: &Program, left: u16, right: u16) -> bool {
    let mut left_values = Vec::new();
    let mut right_values = Vec::new();
    collect(&program.operations, left, &mut left_values);
    collect(&program.operations, right, &mut right_values);
    let Some(value) = left_values.first() else {
        return false;
    };
    value.value_type == ValueType::Target
        && program.parameters.contains(value)
        && !right_values.is_empty()
        && left_values
            .iter()
            .chain(&right_values)
            .all(|other| other == value)
}

fn collect(operations: &[Operation], tag: u16, values: &mut Vec<Register>) {
    for operation in operations {
        match operation {
            Operation::Capture { capture_tag, value } if *capture_tag == tag => values.push(*value),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                collect(then_operations, tag, values);
                collect(else_operations, tag, values);
            }
            Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => collect(operations, tag, values),
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn conditional_aliases_require_the_same_parameter() {
        let target = Register::new(0, ValueType::Target);
        let other = Register::new(1, ValueType::Target);
        let capture = |capture_tag, value| Operation::Capture { capture_tag, value };
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: vizier_rules::ProgramKind::Resolution,
            parameters: vec![target, other],
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![
                Operation::If {
                    condition: Register::new(2, ValueType::Bool),
                    then_operations: vec![capture(0, target), capture(4, target)],
                    else_operations: vec![capture(0, target)],
                },
                Operation::Return,
            ],
        };
        assert!(same_target(&program, 0, 4));
        program.operations.push(capture(4, other));
        assert!(!same_target(&program, 0, 4));
        assert!(!same_target(&program, 0, 5));
    }
}
