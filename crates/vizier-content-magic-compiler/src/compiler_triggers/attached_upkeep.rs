//! Upkeep triggers an Aura or Equipment reads from the permanent it is
//! attached to, including the optional payment its controller may make.

use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, TriggerControllerScope, TriggerSpec,
    TriggerStep, TriggerSubject,
};
use vizier_rules::{Program, ProposalKind};

pub(crate) fn uses_observed_subject(spec: &AbilitySpec, trigger: &TriggerSpec) -> bool {
    trigger.step == Some(TriggerStep::Upkeep)
        && match spec.effects.as_slice() {
            [
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::AttachedObject,
                },
            ]
            | [
                EffectSpec::UpkeepAttachedControllerDamage { .. },
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                },
            ] => trigger.resolution_payment.is_some(),
            [EffectSpec::UpkeepAttachedControllerDamage { .. }] => {
                trigger.resolution_sacrifice.is_some()
            }
            [
                EffectSpec::PaymentProtectedDestruction {
                    selection:
                        crate::DestructionPaymentSelection::Recipient(EffectRecipient::AttachedObject),
                    payer: crate::DestructionPaymentPayer::ObservedPlayer,
                    ..
                },
            ] => true,
            _ => false,
        }
}

/// The attached permanent is a trigger-time operand of an optional sacrifice,
/// even though the damage branch itself only needs the captured player.
pub(crate) fn lower_attached_controller_sacrifice_damage(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || trigger.event != crate::TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || spec.resolution_sacrifice.is_none()
    {
        return None;
    }
    let [EffectSpec::UpkeepAttachedControllerDamage { amount }] = spec.effects.as_slice() else {
        return None;
    };
    Some(crate::compiler_effects::attached_player_effect_trigger(
        *amount,
        ProposalKind::Damage,
    ))
}
