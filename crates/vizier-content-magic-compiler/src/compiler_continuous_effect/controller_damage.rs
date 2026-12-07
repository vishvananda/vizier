use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};

use super::{
    KEYWORD_CAPTURE, POWER_CAPTURE, TARGET_CAPTURE, TOUGHNESS_CAPTURE,
    captured_power_toughness_contribution_for_recipient, duration_kind, recipient_capture,
    value_captures,
};

pub(super) fn characteristic_contributions(effects: &[EffectSpec]) -> Option<Vec<Program>> {
    match effects {
        [
            EffectSpec::Pump {
                recipient: EffectRecipient::Source,
                ..
            },
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                recipient: EffectRecipient::AbilityController,
                ..
            }),
        ] => Some(vec![
            captured_power_toughness_contribution_for_recipient(
                ContributionKind::ModifyPowerToughness,
                EffectRecipient::Source,
            )
            .expect("source is a characteristic recipient"),
        ]),
        [
            EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Source,
                ..
            },
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                recipient: EffectRecipient::AbilityController,
                ..
            }),
        ] => Some(vec![captured_keyword_contribution_for_recipient(
            EffectRecipient::Source,
        )]),
        _ => None,
    }
}

pub(crate) fn self_characteristic_and_controller_damage_resolution(
    spec: &AbilitySpec,
) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Activated || !spec.targets.is_empty() {
        return None;
    }
    let [
        characteristic,
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = duration_kind(spec.duration.clone()?);
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let damage = Register::new(3, ValueType::Int);
    let duration_register = Register::new(4, ValueType::Duration);
    let mut captures = vec![recipient_capture(EffectRecipient::Source)?];
    let mut operations = Vec::new();
    match characteristic {
        EffectSpec::Pump {
            power: NumberExpr::Constant(power),
            toughness: NumberExpr::Constant(toughness),
            recipient: EffectRecipient::Source,
        } => {
            let power_register = Register::new(5, ValueType::Int);
            let toughness_register = Register::new(6, ValueType::Int);
            operations.extend([
                Operation::ConstInt {
                    out: power_register,
                    value: *power,
                },
                Operation::ConstInt {
                    out: toughness_register,
                    value: *toughness,
                },
                Operation::Capture {
                    capture_tag: POWER_CAPTURE,
                    value: power_register,
                },
                Operation::Capture {
                    capture_tag: TOUGHNESS_CAPTURE,
                    value: toughness_register,
                },
            ]);
            captures.extend(value_captures());
        }
        EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::Source,
        } => {
            let keyword_register = Register::new(5, ValueType::Int);
            operations.extend([
                Operation::ConstInt {
                    out: keyword_register,
                    value: keyword.runtime_tag(),
                },
                Operation::Capture {
                    capture_tag: KEYWORD_CAPTURE,
                    value: keyword_register,
                },
            ]);
            captures.push(CaptureSpec {
                tag: KEYWORD_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            });
        }
        _ => return None,
    }
    operations.extend([
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: source,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstInt {
            out: damage,
            value: *amount,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            inputs: vec![controller, damage],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability, controller],
        captures,
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

pub(crate) fn captured_keyword_contribution_for_recipient(recipient: EffectRecipient) -> Program {
    let keyword = Register::new(0, ValueType::Int);
    let mut captures = vec![recipient_capture(recipient).expect("characteristic recipient")];
    captures.push(CaptureSpec {
        tag: KEYWORD_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures,
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: keyword,
                capture_tag: KEYWORD_CAPTURE,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: vec![keyword],
            },
            Operation::Return,
        ],
    }
}
