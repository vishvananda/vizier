#![forbid(clippy::wildcard_enum_match_arm)]
//! A validated player parameter is an announced target, not a captured player.
use vizier_rules::{Operation, Program, Register};

pub(super) fn is_validated_target(program: &Program, parameter: Register) -> bool {
    validates(&program.operations, parameter, false)
}

pub(super) fn is_controlled_source(program: &Program, parameter: Register) -> bool {
    validates(&program.operations, parameter, true)
}

fn validates(operations: &[Operation], parameter: Register, source_only: bool) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            *target == parameter
                && (!source_only
                    || matches!(
                        *target_spec,
                        vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC
                            | vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
                    ))
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            validates(then_operations, parameter, source_only)
                || validates(else_operations, parameter, source_only)
        }
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            validates(operations, parameter, source_only)
        }
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::LoadCapture { .. }
        | Operation::AsObjectSet { .. }
        | Operation::AsTarget { .. }
        | Operation::CheckedNegate { .. }
        | Operation::Query { .. }
        | Operation::Select { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ResolveRegion { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedDivide { .. }
        | Operation::ProposeEvent { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitRestriction { .. }
        | Operation::ApplyAction { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::Fail { .. }
        | Operation::Return => false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, ProgramKind, ValueType};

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
