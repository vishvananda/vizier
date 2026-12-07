//! Upkeep triggers an Aura or Equipment reads from the permanent it is
//! attached to, including the optional payment its controller may make.

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectRecipient, EffectSpec, ManaCostExpr,
    PermanentType, ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentSpec,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerSpec,
    TriggerStep, TriggerSubject,
};
use vizier_rules::{Program, ProposalKind};

fn observed_upkeep() -> TriggerSpec {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    trigger
}

fn payment(mana_cost: ManaCostExpr, effect_on: ResolutionPaymentOutcome) -> ResolutionPaymentSpec {
    ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::Fixed(mana_cost),
        payer: TriggerPlayer::ActivePlayer,
        effect_on,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    }
}

pub(crate) fn pay_to_untap(
    mana_cost: ManaCostExpr,
    uses_that: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = observed_upkeep();
    trigger.resolution_payment = Some(payment(mana_cost, ResolutionPaymentOutcome::Paid));
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::AttachedObject,
            }],
        ),
        "trigger.upkeep_attached_controller_may_pay_untap",
        if uses_that {
            "trigger.resolution_optional_mana_payment_that_creature"
        } else {
            "trigger.resolution_optional_mana_payment"
        },
    )
}

pub(crate) fn pay_or_damage_and_tap(
    mana_cost: ManaCostExpr,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = observed_upkeep();
    trigger.resolution_payment = Some(payment(mana_cost, ResolutionPaymentOutcome::Declined));
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::UpkeepAttachedControllerDamage { amount },
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                },
            ],
        ),
        "trigger.upkeep_attached_controller_may_pay_damage_and_tap",
        "trigger.upkeep_attached_controller_may_pay_damage_and_tap",
    )
}

pub(crate) fn pay_any_amount_to_prevent_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        super::step_trigger_with_resolution_ast(
            TriggerControllerScope::Any,
            Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::AnyAmount,
                payer: TriggerPlayer::ActivePlayer,
                effect_on: ResolutionPaymentOutcome::Paid,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: vec![EffectSpec::UpkeepAttachedControllerDamage { amount }],
            }),
            None,
            EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { amount },
        ),
        "trigger.upkeep_attached_controller_any_mana_prevent_damage",
        "trigger.resolution_variable_mana_payment",
    )
}

pub(crate) fn sacrifice_artifact_or_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = observed_upkeep();
    trigger.resolution_sacrifice = Some(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact]),
        controller: TriggerPlayer::ActivePlayer,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: 0,
        effect_on: crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable,
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::UpkeepAttachedControllerDamage { amount }],
        ),
        "trigger.upkeep_attached_controller_may_sacrifice_artifact_damage",
        "trigger.upkeep_attached_controller_may_sacrifice_artifact_damage",
    )
}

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

pub(crate) fn upkeep_counter(
    counter: crate::CounterKind,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    use crate::CounterKind;
    if !matches!(
        counter,
        CounterKind::PlusOnePlusOne
            | CounterKind::MinusOneMinusOne
            | CounterKind::MinusZeroMinusOne
    ) {
        return None;
    }
    let ast = AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: crate::TriggerEventKind::StepOrPhase,
            step: Some(TriggerStep::Upkeep),
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::AttachedController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: crate::EffectRecipient::AttachedObject,
            },
        )],
        duration: None,
    };
    Some((
        ast,
        "trigger.upkeep_attached_controller_counter",
        "counter.change_attached_object",
    ))
}

pub(crate) fn destroy_land_unless_paid(
    mana: u32,
    life: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            observed_upkeep(),
            vec![EffectSpec::PaymentProtectedDestruction {
                selection: crate::DestructionPaymentSelection::Recipient(
                    crate::EffectRecipient::AttachedObject,
                ),
                regeneration_allowed: true,
                payer: crate::DestructionPaymentPayer::ObservedPlayer,
                mana,
                life,
            }],
        ),
        "trigger.upkeep_attached_land_destroy_unless_paid",
        "trigger.attached_land_destroy_unless_paid",
    )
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
