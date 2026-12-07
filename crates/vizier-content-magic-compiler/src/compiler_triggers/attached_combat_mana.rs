//! Combat damage by a source creature produces mana for its controller.
use crate::{
    AbilityAst, AbilityZone, EffectSpec, ManaAmount, ManaColor, SourceTapCondition,
    TargetSpecPredicate, TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn captured_mana(color: ManaColor) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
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
                object_filter: Some(TargetSpecPredicate::Player),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::SourceCombatDamage,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddManaUntilEndOfTurn {
                    color,
                    amount: ManaAmount::CapturedDamage,
                },
            }],
            duration: None,
        },
        "trigger.source_combat_damage_add_mana",
        "trigger.resolution_turn_lived_mana_by_damage",
    )
}

#[cfg(test)]
#[path = "attached_combat_mana_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::mark_of_sakiko_oracle_compiles_and_renders();
}
