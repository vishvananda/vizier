use super::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, activated_effects,
};
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

pub(crate) fn keyword_and_controller_damage(
    activation: crate::ActivationSpec,
    keyword: crate::GrantedKeyword,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.self_keyword_and_controller_damage_eot",
        "continuous.grant_keyword_until_end_of_turn_and_controller_damage",
    )
}
pub(crate) fn pump_and_controller_damage(
    activation: crate::ActivationSpec,
    stats: [i64; 2],
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_pump_and(
            activation,
            stats,
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::AbilityController,
            }),
        ),
        "activated.self_pump_and_controller_damage_eot",
        "continuous.pump_until_end_of_turn_and_controller_damage",
    )
}

pub(crate) fn pump_and_ignore_defender(
    activation: crate::ActivationSpec,
    stats: [i64; 2],
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_pump_and(
            activation,
            stats,
            EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None },
        ),
        "activated.self_pump_and_ignore_defender_eot",
        "continuous.pump_and_ignore_defender_until_end_of_turn",
    )
}

fn source_pump_and(
    activation: crate::ActivationSpec,
    [power, toughness]: [i64; 2],
    followup: EffectSpec,
) -> AbilityAst {
    activated_effects(
        activation,
        Vec::new(),
        vec![
            EffectSpec::Pump {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Source,
            },
            followup,
        ],
        Some(EffectDuration::UntilEndOfTurn),
    )
}

pub fn lower_self_keyword_next_untap_and_tap(spec: &crate::AbilitySpec) -> Option<Program> {
    if !matches!(spec.kind, crate::AbilityKind::Activated)
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || !matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::GrantKeyword {
                    keyword: _,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ReplacementEffect(
                    crate::ReplacementEffectSpec::UntapDuringControllersUntapStep {
                        recipient: EffectRecipient::Source,
                    },
                ),
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::Source,
                },
            ]
        )
    {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let keyword = Register::new(2, ValueType::Int);
    let end_of_turn = Register::new(3, ValueType::Duration);
    let source_target = Register::new(4, ValueType::Target);
    let tapped = Register::new(5, ValueType::Bool);
    let next_untap = Register::new(6, ValueType::Duration);
    let EffectSpec::GrantKeyword {
        keyword: granted_keyword,
        ..
    } = &spec.effects[0]
    else {
        return None;
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: vec![
            CaptureSpec {
                tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: crate::compiler_continuous_effect::KEYWORD_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: keyword,
                value: granted_keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: source,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::KEYWORD_CAPTURE,
                value: keyword,
            },
            Operation::ConstDuration {
                out: end_of_turn,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, end_of_turn],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![source_target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstDuration {
                out: next_untap,
                value: DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, next_untap],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
