//! Typed upkeep payment parsing for source destruction with a linked damage rider.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{EffectRecipient, EffectSpec, TriggerEffect, TriggerPlayer};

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
