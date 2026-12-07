//! Identify a trigger parameter as its controller, independently of event players.
use crate::{EffectSpec, TriggerEffect, TriggerPlayer};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind};
use vizier_rules::{Operation, Program, Register, ValueType};

pub(crate) fn bind(program: &mut Program, controller: Register) {
    vizier_content_magic::attached_player_trigger_programs::bind_controller(program, controller);
}

/// Tap observations capture the tapped permanent's controller. A controller
/// draw must bind its own recipient rather than consume that event player.
/// Source-death draws retain their existing byte representation: those events
/// already default the player operand to the ability controller.
pub(super) fn binds_cast_payment_to_caster(spec: &crate::AbilitySpec) -> bool {
    spec.trigger
        .as_ref()
        .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::SpellCast)
        && spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_payment.as_ref())
            .is_some_and(|payment| {
                payment.payer == TriggerPlayer::SubjectController
                    && matches!(
                        payment.cost,
                        crate::ResolutionPaymentCostSpec::DynamicGeneric(
                            crate::ResolutionNumberExpressionSpec::SourcePower,
                        )
                    )
            })
}

pub(super) fn lower_cast_payment_draw(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !binds_cast_payment_to_caster(spec) {
        return None;
    }
    let mut program = crate::compiler_numeric::player_draw_trigger(*count);
    let controller = program.parameters[0];
    bind(&mut program, controller);
    Some(program)
}

pub(super) fn lower_attached_tap_draw(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            matches!(
                trigger.event,
                crate::TriggerEventKind::PermanentTapped | crate::TriggerEventKind::BecomesUntapped
            ) && trigger.subject == crate::TriggerSubject::AttachedObject
        })
    {
        return None;
    }
    let [
        EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut program = crate::compiler_numeric::player_draw_trigger(*count);
    let controller = program.parameters[0];
    bind(&mut program, controller);
    Some(program)
}

pub(super) fn lower_optional_action(effect: &EffectSpec) -> Option<Program> {
    let (action, amount) = match effect {
        EffectSpec::OptionalDraw {
            count,
            recipient: crate::EffectRecipient::AbilityController,
        }
        | EffectSpec::PlayerMayDraw { count, .. } => (ActionKind::MayDrawCards, i64::from(*count)),
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::MayGainLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        } => (ActionKind::OptionalLifeGain, *amount),
        _ => return None,
    };
    let player = Register::new(0, ValueType::Player);
    let amount_register = Register::new(1, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: amount_register,
                value: amount,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player, amount_register],
                continuation_slot: Some(0),
                item_bound: u16::try_from(amount).unwrap_or(u16::MAX),
            },
            Operation::Return,
        ],
    };
    if matches!(
        effect,
        EffectSpec::OptionalDraw {
            recipient: crate::EffectRecipient::AbilityController,
            ..
        } | EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::MayGainLife {
                player: TriggerPlayer::AbilityController,
                ..
            }
        }
    ) {
        bind(&mut program, player);
    }
    Some(program)
}
