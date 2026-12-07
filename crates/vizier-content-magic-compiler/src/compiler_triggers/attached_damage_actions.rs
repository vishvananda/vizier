//! Destruction and discard triggers bound to damage involving an enchanted creature.

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, PermanentType, SourceTapCondition,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn recipient_destroy() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attached_damage_trigger(
                TriggerSubject::AttachedObject,
                Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
            ),
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::TriggerEventObject,
                regeneration_allowed: true,
            }],
        ),
        "trigger.attached_creature_damages_creature_destroy_it",
        "trigger.attached_damage_destroy_recipient",
    )
}

fn attached_damage_trigger(
    subject: TriggerSubject,
    object_filter: Option<TargetSpecPredicate>,
) -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::Damage,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

#[cfg(test)]
#[path = "attached_damage_actions_tests.rs"]
pub(crate) mod tests;
