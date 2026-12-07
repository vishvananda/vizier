//! Aura triggers whose subject is the object the source is attached to.

use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerConditionSpec, TriggerControllerScope,
    TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn unblocked_assignment_and_discard() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attached_trigger(
                crate::TriggerEventKind::AttackerUnblocked,
                None,
                TriggerControllerScope::SourceController,
                None,
            ),
            vec![
                EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                    recipient: crate::EffectRecipient::TriggerEventObject,
                    duration: crate::EffectDuration::UntilEndOfTurn,
                },
                EffectSpec::RandomDiscard {
                    count: crate::NumberExpr::Constant(1),
                    recipient: crate::EffectRecipient::TriggerEventPlayer,
                },
            ],
        ),
        "trigger.attached_unblocked_optional_combat_damage",
        "trigger.attacker_unblocked_optional_damage",
    )
}

pub(crate) fn destroy_unless_attacked() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attached_trigger(
                crate::TriggerEventKind::StepOrPhase,
                Some(TriggerStep::End),
                TriggerControllerScope::AttachedController,
                None,
            ),
            vec![EffectSpec::Conditional {
                condition: crate::EffectCondition::ObjectDidNotAttackThisTurn,
                effect: Box::new(EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                }),
                otherwise: None,
            }],
        ),
        "trigger.attached_controller_end_step_destroy_if_no_attack",
        "trigger.end_step_attached_object_attack_condition",
    )
}

fn attached_trigger(
    event: crate::TriggerEventKind,
    step: Option<TriggerStep>,
    controller_scope: TriggerControllerScope,
    intervening_condition: Option<TriggerConditionSpec>,
) -> TriggerSpec {
    TriggerSpec {
        event,
        step,
        additional_events: Vec::new(),
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}
