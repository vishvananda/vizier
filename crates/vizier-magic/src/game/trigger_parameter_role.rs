//! A validated player parameter is an announced target, not a captured player.
pub(super) use vizier_rules::{is_controlled_source, is_validated_target};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{
        CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
    };

    pub(crate) fn announced_player_is_distinct_from_captured_controller() {
        let controller = Register::new(0, ValueType::Player);
        let player_target = Register::new(1, ValueType::Player);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![controller, player_target],
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ValidateTarget {
                    target: player_target,
                    target_spec: 1,
                },
                Operation::Return,
            ],
        };
        assert!(!is_validated_target(&program, controller));
        assert!(is_validated_target(&program, player_target));
    }
}

#[cfg(test)]
#[path = "trigger_parameter_role_opus_tests.rs"]
pub(in crate::game) mod opus_tests;
