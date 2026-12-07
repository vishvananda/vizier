use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{
    AbilityAst, AbilitySpec, BasicLandType, EffectDuration, EffectSpec, ManaColor, SpellEffectSpec,
};

pub(super) const ACTIVATED_MANA_REPLACE_MARKER_CAPTURE: u16 = 6;
const TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE: u16 = 7;

pub(crate) fn temporary_basic_land_mana_addition(
    land_type: BasicLandType,
    output: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: Vec::new(),
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::ManaProduction {
                land_type: Some(land_type),
                controller: None,
                output,
                amount: Some(1),
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.temporary_basic_land_mana_addition",
        "replacement.basic_land_mana_addition",
    )
}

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
    let ability = Register::new(0, ValueType::Ability);
    let marker = Register::new(1, ValueType::Int);
    let duration = Register::new(2, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: vec![CaptureSpec {
            tag: TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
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
                capture_tag: TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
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
    })
}

pub(crate) fn temporary_land_mana_kind(
    activation: crate::ActivationSpec,
    output: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::ManaProduction {
                land_type: None,
                controller: Some(crate::EffectRecipient::AbilityController),
                output,
                amount: None,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.create_land_mana_kind_replacement",
        "replacement.land_mana_kind_override",
    )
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
    let ability = Register::new(0, ValueType::Ability);
    let marker = Register::new(1, ValueType::Int);
    let duration = Register::new(2, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: vec![CaptureSpec {
            tag: ACTIVATED_MANA_REPLACE_MARKER_CAPTURE,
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
                capture_tag: ACTIVATED_MANA_REPLACE_MARKER_CAPTURE,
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
    })
}
