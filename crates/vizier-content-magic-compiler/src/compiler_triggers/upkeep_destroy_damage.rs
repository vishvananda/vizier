//! Typed upkeep payment parsing for source destruction with a linked damage rider.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TriggerControllerScope,
    TriggerEffect, TriggerPlayer, TriggerStep,
};

pub(crate) fn destroy_unless_paid(
    cost: crate::ManaCostExpr,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
        payer: TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Source,
                    regeneration_allowed: true,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount,
                    },
                },
            ],
        ),
        "trigger.upkeep_destroy_unless_paid_damage",
        "trigger.upkeep_destroy_then_controller_damage",
    )
}

pub(crate) fn lower(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Source,
            regeneration_allowed,
        },
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        },
    ] = effects
    else {
        return None;
    };

    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let allow_regeneration = Register::new(2, ValueType::Bool);
    let amount_register = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::DamageControllerWhenSourceDestroyed),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ConstBool {
                out: allow_regeneration,
                value: *regeneration_allowed,
            },
            Operation::ConstInt {
                out: amount_register,
                value: *amount,
            },
            Operation::ApplyAction {
                kind: ActionKind::DamageControllerWhenSourceDestroyed,
                inputs: vec![source, controller, allow_regeneration, amount_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
