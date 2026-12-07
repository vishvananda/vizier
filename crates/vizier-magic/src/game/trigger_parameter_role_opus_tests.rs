use super::is_validated_target;
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

pub(in crate::game) fn conditional_player_targets_are_announced() {
    let player = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let holds = Register::new(2, ValueType::Bool);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, player],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::ValidateTarget {
                    target: player,
                    target_spec: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    assert!(is_validated_target(&program, player));
    assert!(!is_validated_target(&program, controller));
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &mut program.operations[0]
    {
        std::mem::swap(then_operations, else_operations);
    }
    assert!(is_validated_target(&program, player));
}
