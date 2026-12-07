use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::{EffectDuration, NumberExpr, NumberVariable};

use super::{
    KEYWORD_CAPTURE, POWER_CAPTURE, TOUGHNESS_CAPTURE, duration_kind, scalar_register,
    value_captures,
};

pub(crate) fn pump_resolution_for_attached_object(
    power: &NumberExpr,
    toughness: &NumberExpr,
    duration: EffectDuration,
) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let chosen_x = Register::new(1, ValueType::Int);
    let uses_chosen_x = [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let mut parameters = vec![ability];
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let mut next_register = u16::try_from(parameters.len()).expect("attached pump parameters");
    let mut operations = Vec::new();
    let power = scalar_register(power, chosen_x, &mut next_register, &mut operations);
    let toughness = scalar_register(toughness, chosen_x, &mut next_register, &mut operations);
    let duration_register = Register::new(next_register, ValueType::Duration);
    operations.extend([
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::AttachmentContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: attached_object_captures(value_captures().to_vec()),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::AttachmentContinuousEffect,
        )]),
        operations,
    }
}

pub(crate) fn keyword_resolution_for_attached_object(
    keyword: crate::GrantedKeyword,
    duration: EffectDuration,
) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let value = Register::new(1, ValueType::Int);
    let duration_register = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: attached_object_captures(vec![CaptureSpec {
            tag: KEYWORD_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        }]),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::AttachmentContinuousEffect,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: value,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: KEYWORD_CAPTURE,
                value,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachmentContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn attached_object_captures(mut captures: Vec<CaptureSpec>) -> Vec<CaptureSpec> {
    captures.push(CaptureSpec {
        tag: super::TARGET_CAPTURE,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    captures.sort_by_key(|capture| capture.tag);
    captures
}

pub(crate) fn set_tapped_attached_object_resolution(tapped: bool) -> Program {
    let tapped_register = Register::new(0, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TapStateProposal,
            Capability::CoreAction(ActionKind::AttachmentTapState),
        ]),
        operations: vec![
            Operation::ConstBool {
                out: tapped_register,
                value: tapped,
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachmentTapState,
                inputs: vec![tapped_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

// Each branch captures its own numbers before creating the same contribution.
pub(crate) fn choice_resolution(alternatives: [[i64; 2]; 2]) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let player = Register::new(1, ValueType::Player);
    let mut program = pump_resolution_for_attached_object(
        &NumberExpr::Constant(0),
        &NumberExpr::Constant(0),
        EffectDuration::UntilEndOfTurn,
    );
    let branches = alternatives.map(|[power, toughness]| {
        let mut branch = pump_resolution_for_attached_object(
            &NumberExpr::Constant(power),
            &NumberExpr::Constant(toughness),
            EffectDuration::UntilEndOfTurn,
        )
        .operations;
        // The scalar scratch registers follow the decision's live registers.
        for operation in &mut branch {
            match operation {
                Operation::ConstInt { out, .. } | Operation::ConstDuration { out, .. } => {
                    out.index += 4;
                }
                Operation::Capture { value, .. } => value.index += 4,
                Operation::ApplyAction { inputs, .. } => inputs[1].index += 4,
                _ => {}
            }
        }
        branch.pop();
        branch
    });
    program.parameters = vec![ability, player];
    program
        .required_capabilities
        .extend([Capability::CandidateSelection, Capability::PlayerDecision]);
    program.operations = vizier_content_text::binary_choice::operations(player, 2, 0, branches);
    program.operations.push(Operation::Return);
    program
}
