use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, IR_VERSION,
    Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

use crate::{
    AbilityAst, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, ObjectNumericValue,
    TargetSpecPredicate,
};

pub(crate) fn activate(
    activation: ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(target)],
            mode_choice: None,
            effects: delayed_effects(),
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.delayed_target_life_gain",
        "combat.delayed_target_attacker_life_gain",
    )
}

pub(super) fn delayed_effects() -> Vec<EffectSpec> {
    vec![
        EffectSpec::ObjectValueChange {
            object: EffectRecipient::Target,
            player: EffectRecipient::AbilityController,
            value: ObjectNumericValue::Power,
            proposal: vizier_rules::ProposalKind::LifeChange,
            divisor: 1,
        },
        EffectSpec::CreateRuleEffect {
            rule: CapturedRuleKind::AssignsNoCombatDamage,
            recipient: EffectRecipient::Target,
            duration: EffectDuration::UntilEndOfTurn,
        },
    ]
}

pub(super) fn is_delayed_effects(effects: &[EffectSpec]) -> bool {
    effects == delayed_effects()
}

pub(super) fn schedule_program(effect_duration: &EffectDuration) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateDelayedTriggeredAbility),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: crate::compiler_continuous_effect::duration_kind(effect_duration.clone()),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn trigger_program() -> Program {
    let attacker = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Object);
    let controller = Register::new(2, ValueType::Player);
    let power = Register::new(3, ValueType::Int);
    let attacker_target = Register::new(4, ValueType::Target);
    let assignment = crate::compiler_rule_effect::lower(
        CapturedRuleKind::AssignsNoCombatDamage,
        attacker_target,
        Register::new(5, ValueType::Duration),
        Register::new(6, ValueType::CapturedRule),
        DurationKind::UntilEndOfTurn,
    )
    .expect("typed no-assignment rule");
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attacker, target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::OptionalLifeGain),
            assignment.capability,
        ]),
        operations: vec![
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![target],
            },
            Operation::ApplyAction {
                kind: ActionKind::OptionalLifeGain,
                inputs: vec![controller, power],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::AsTarget {
                out: attacker_target,
                input: attacker,
            },
        ]
        .into_iter()
        .chain(assignment.operations)
        .chain([Operation::Return])
        .collect(),
    }
}
