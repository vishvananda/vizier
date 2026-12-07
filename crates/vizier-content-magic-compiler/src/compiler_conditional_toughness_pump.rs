use std::collections::BTreeSet;

use crate::ability_spec::one;
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec,
    PermanentType, SpellEffectSpec, TargetSpecPredicate,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, Register, ValueType,
};

pub(crate) fn toughness_pump(
    threshold: i64,
    power: i64,
    high_toughness: i64,
    low_toughness_subtract: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::TargetToughnessConditionalPump {
                threshold,
                power,
                high_toughness,
                low_toughness_subtract,
                recipient: EffectRecipient::Target,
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
        "spell.target_toughness_conditional_pump_eot",
        "continuous.target_toughness_conditional_pump_eot",
    )
}

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::TargetToughnessConditionalPump {
            threshold,
            power,
            high_toughness,
            low_toughness_subtract,
            recipient: EffectRecipient::Target,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || !matches!(spec.duration, Some(EffectDuration::UntilEndOfTurn))
        || spec.targets.len() != 1
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let toughness = Register::new(2, ValueType::Int);
    let threshold_register = Register::new(3, ValueType::Int);
    let condition = Register::new(4, ValueType::Bool);
    let power_register = Register::new(5, ValueType::Int);
    let high_toughness_register = Register::new(6, ValueType::Int);
    let one_register = Register::new(7, ValueType::Int);
    let remaining = Register::new(8, ValueType::Int);
    let low_toughness_register = Register::new(9, ValueType::Int);
    let duration = Register::new(10, ValueType::Duration);
    let create = |toughness_register| {
        vec![
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TOUGHNESS_CAPTURE,
                value: toughness_register,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
        ]
    };
    let mut high_operations = vec![Operation::ConstInt {
        out: high_toughness_register,
        value: *high_toughness,
    }];
    high_operations.extend(create(high_toughness_register));
    let mut low_operations = vec![
        Operation::ConstInt {
            out: one_register,
            value: *low_toughness_subtract,
        },
        Operation::CheckedSubtract {
            out: remaining,
            left: toughness,
            right: one_register,
        },
        Operation::CheckedNegate {
            out: low_toughness_register,
            input: remaining,
        },
    ];
    low_operations.extend(create(low_toughness_register));
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: crate::compiler_continuous_captures::effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: toughness,
                kind: QueryKind::TargetToughness,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: threshold_register,
                value: *threshold,
            },
            Operation::CompareInt {
                out: condition,
                left: toughness,
                right: threshold_register,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstInt {
                out: power_register,
                value: *power,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::POWER_CAPTURE,
                value: power_register,
            },
            Operation::ConstDuration {
                out: duration,
                value: vizier_rules::DurationKind::UntilEndOfTurn,
            },
            Operation::If {
                condition,
                then_operations: high_operations,
                else_operations: low_operations,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::TargetToughnessConditionalPump {
            recipient: EffectRecipient::Target,
            ..
        }]
    )
    .then(|| vec![crate::compiler_continuous_effect::captured_power_toughness_contribution()])
}
