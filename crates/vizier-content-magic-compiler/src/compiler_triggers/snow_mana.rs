//! Lowering for Island mana triggers whose bonus depends on snow status.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, ManaColor, SourceTapCondition, TargetSpecPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerSpec, TriggerSubject,
};
use vizier_rules::Program;

pub(crate) fn restricted_island_bonus() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AbilityActivated,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: TriggerActivationCostFilter::TapsSource,
                activation_kind_filter: TriggerActivationKindFilter::Mana,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentSubtype("Island".to_owned())),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::MayAddManaForSnowLand {
                    color: ManaColor::Blue,
                    normal_amount: 1,
                    snow_amount: 2,
                },
            }],
            duration: None,
        },
        "trigger.mana_conditional_snow_bonus",
        "trigger.mana_conditional_snow_bonus",
    )
}

pub(crate) fn program(color: ManaColor, normal_amount: u32, snow_amount: u32) -> Program {
    vizier_content_magic::SnowManaBonus {
        resource: color as i64,
        normal: normal_amount,
        extra: snow_amount,
    }
    .program()
}
