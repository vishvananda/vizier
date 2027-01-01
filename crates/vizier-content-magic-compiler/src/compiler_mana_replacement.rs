use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectDuration, EffectSpec};

pub(super) const ACTIVATED_MANA_REPLACE_MARKER_CAPTURE: u16 = 6;
pub(crate) const TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE: u16 = 7;

pub(super) fn continuous_contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    if spec.duration != Some(EffectDuration::UntilEndOfTurn) {
        return None;
    }
    if let [
        EffectSpec::ManaProduction {
            land_type: Some(land_type),
            controller: None,
            output,
            amount: Some(amount),
        },
    ] = spec.effects.as_slice()
    {
        return Some(vec![
            crate::compiler_continuous_effect::parity::mana_production_contribution(
                vizier_rules::ContributionKind::AddManaOnTap,
                TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
                Some(*land_type),
                *output,
                Some(*amount),
            ),
        ]);
    }
    let [
        EffectSpec::ManaProduction {
            land_type: None,
            controller: Some(crate::EffectRecipient::AbilityController),
            output,
            amount: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vec![
        crate::compiler_continuous_effect::parity::mana_production_contribution(
            vizier_rules::ContributionKind::ReplaceManaProduction,
            ACTIVATED_MANA_REPLACE_MARKER_CAPTURE,
            None,
            *output,
            None,
        ),
    ])
}

pub(super) fn lower_temporary_basic_land_mana_addition(spec: &AbilitySpec) -> Option<Program> {
    if spec.duration != Some(EffectDuration::UntilEndOfTurn) {
        return None;
    }
    let [
        EffectSpec::ManaProduction {
            land_type: Some(_land_type),
            controller: None,
            output: _output,
            amount: Some(1),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(temporary_program(
        TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
    ))
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::ManaProduction {
        land_type: None,
        controller: Some(crate::EffectRecipient::AbilityController),
        amount: None,
        ..
    } = effect
    else {
        return None;
    };
    Some(temporary_program(ACTIVATED_MANA_REPLACE_MARKER_CAPTURE))
}

/// A single choice of color for each complete production, with the same
/// creation marker and expiration as a fixed per-unit replacement.
pub(crate) fn choose_land_tap_color() -> (Program, Program) {
    let resolution = temporary_program(ACTIVATED_MANA_REPLACE_MARKER_CAPTURE);
    let contribution = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: resolution.captures.clone(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::ChooseLandTapColor,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    };
    (resolution, contribution)
}

/// Temporary land-mana changes use the same lifetime and capture
/// contract. The contribution decides whether to add or replace mana.
pub(crate) fn temporary_program(tag: u16) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let marker = Register::new(1, ValueType::Int);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: vec![CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: marker,
                value: 1,
            },
            Operation::Capture {
                capture_tag: tag,
                value: marker,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
