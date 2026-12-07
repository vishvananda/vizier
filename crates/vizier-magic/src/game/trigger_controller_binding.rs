//! A typed controller capture binds to the stack ability's locked controller.
use vizier_rules::{CaptureKind, Operation, Program, Register, ValueType};

pub(super) fn parameter(program: &Program) -> Option<Register> {
    program.captures.iter().find_map(|capture| {
        if capture.kind != CaptureKind::ControllerAtCreation
            || capture.value_type != ValueType::Player
        {
            return None;
        }
        program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Capture { capture_tag, value }
                    if *capture_tag == capture.tag
                        && value.value_type == ValueType::Player
                        && program.parameters.contains(value) =>
                {
                    Some(*value)
                }
                _ => None,
            })
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{CaptureSpec, ProgramKind};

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
