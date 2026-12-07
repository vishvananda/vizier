use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ContributionKind, DurationKind, IR_VERSION,
    Operation, Program, ProgramKind, Register, ValueType,
};

use super::{CONTROLLER_CAPTURE, TARGET_CAPTURE};
use crate::compiler_continuous_captures::{
    source_chosen_color_effect_captures, source_controller_effect_captures,
};
use crate::{AbilitySpec, EffectPlayer, EffectRecipient, EffectSpec};

pub(super) fn captured_color_contribution() -> Program {
    captured_color_contribution_with_tag(super::COLOR_CAPTURE)
}

pub(super) fn captured_color_contribution_with_tag(capture_tag: u16) -> Program {
    captured_color_contribution_at(EffectRecipient::Target, capture_tag)
}

fn captured_color_contribution_at(recipient: EffectRecipient, value_capture: u16) -> Program {
    let captures = vec![
        super::recipient_capture(recipient).expect("supported color recipient"),
        vizier_rules::CaptureSpec {
            tag: value_capture,
            kind: vizier_rules::CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    captured_color_contribution_with_captures(captures, value_capture)
}

fn captured_color_contribution_with_captures(
    captures: Vec<vizier_rules::CaptureSpec>,
    value_capture: u16,
) -> Program {
    let color = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures,
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: color,
                capture_tag: value_capture,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetColor,
                inputs: vec![color],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn source_chosen_color_contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: source_chosen_color_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::SetSourceChosenColor,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(super) fn source_target_controller_resolution(spec: &AbilitySpec) -> Option<Program> {
    let is_transfer = |effects: &[EffectSpec]| {
        matches!(
            effects,
            [EffectSpec::SetController {
                recipient: EffectRecipient::Source,
                controller: EffectPlayer::Target,
            },]
        )
    };
    let parity = match spec.effects.as_slice() {
        effects if is_transfer(effects) => None,
        [effect] => Some(source_controller_transfer_parity(effect)?),
        _ => return None,
    };
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability, target],
        captures: source_controller_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: source,
            },
            Operation::Capture {
                capture_tag: CONTROLLER_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    if let Some(even) = parity {
        let (mut operations, holds) =
            crate::compiler_trigger_condition::permanent_count_parity_test(duration, even);
        let mut transfer = std::mem::take(&mut program.operations);
        let validate = transfer.remove(0);
        assert!(matches!(transfer.pop(), Some(Operation::Return)));
        operations.insert(0, validate);
        operations.extend([
            Operation::If {
                condition: holds,
                then_operations: transfer,
                else_operations: Vec::new(),
            },
            Operation::Return,
        ]);
        program.operations = operations;
        program
            .required_capabilities
            .extend([Capability::CandidateSelection, Capability::RegionQuery]);
    }
    Some(program)
}

pub(super) fn source_controller_transfer_parity(effect: &EffectSpec) -> Option<bool> {
    let EffectSpec::BinaryBranch {
        kind: crate::BinaryBranchKind::PermanentCountParity,
        success,
        failure,
    } = effect
    else {
        return None;
    };
    let transfer = EffectSpec::SetController {
        recipient: EffectRecipient::Source,
        controller: EffectPlayer::Target,
    };
    match (success.as_slice(), failure.as_slice()) {
        ([], [effect]) if *effect == transfer => Some(true),
        ([effect], []) if *effect == transfer => Some(false),
        _ => None,
    }
}
