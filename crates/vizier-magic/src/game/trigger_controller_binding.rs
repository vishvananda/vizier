//! A typed controller capture binds to the stack ability's locked controller.
pub(super) use vizier_content_magic::trigger_controller_parameter as parameter;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{
        CaptureKind, CaptureSpec, Operation, Program, ProgramKind, Register, ValueType,
    };

    pub(crate) fn only_typed_controller_captures_bind_a_player_parameter() {
        let player = Register::new(0, ValueType::Player);
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![player],
            captures: vec![CaptureSpec {
                tag: 3,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }],
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![
                Operation::Capture {
                    capture_tag: 3,
                    value: player,
                },
                Operation::Return,
            ],
        };
        assert_eq!(parameter(&program), Some(player));
        program.captures[0].kind = CaptureKind::ChosenValue;
        assert_eq!(parameter(&program), None);
        program.captures[0].kind = CaptureKind::ControllerAtCreation;
        program.parameters.clear();
        assert_eq!(parameter(&program), None);
    }
}
