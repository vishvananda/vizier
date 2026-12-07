use super::{EffectSpec, TargetSpecPredicate, TriggerSpec};
use crate::{
    AbilityAst, ManaColor, PermanentType, SourceTapCondition, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

pub(crate) fn land_player_damage(amount: i64) -> AbilityAst {
    mana_activation(
        TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage {
                player: TriggerPlayer::ActivePlayer,
                amount,
            },
        },
    )
}

pub(crate) fn attached_land_add_mana(color: ManaColor, amount: u32) -> AbilityAst {
    mana_activation(
        TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddMana {
                player: TriggerPlayer::ActivePlayer,
                color,
                amount,
            },
        },
    )
}

pub(crate) fn attached_land_add_source_chosen_color_mana(amount: u32) -> AbilityAst {
    mana_activation(
        TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddManaOfSourceChosenColor {
                player: TriggerPlayer::ActivePlayer,
                amount,
            },
        },
    )
}

pub(crate) fn land_add_produced_mana(amount: u32) -> AbilityAst {
    mana_activation(
        TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddManaOfProducedKind {
                player: TriggerPlayer::ActivePlayer,
                amount,
            },
        },
    )
}

pub(crate) fn land_subtype_add_mana(subtype: &str, color: ManaColor, amount: u32) -> AbilityAst {
    let land_type = crate::BasicLandType::ALL
        .into_iter()
        .find(|land_type| land_type.oracle_name() == subtype);
    mana_activation(
        TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentSubtype(subtype.to_owned())),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        land_type.map_or(
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddMana {
                    player: TriggerPlayer::ActivePlayer,
                    color,
                    amount,
                },
            },
            |land_type| EffectSpec::ManaProduction {
                land_type: Some(land_type),
                controller: None,
                output: color,
                amount: Some(amount),
            },
        ),
    )
}

fn mana_activation(trigger: TriggerSpec, effect: EffectSpec) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}
