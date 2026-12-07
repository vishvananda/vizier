use super::{EffectSpec, TargetSpecPredicate, TriggerSpec};
use crate::{
    AbilityAst, ManaCostExpr, ResolutionPaymentCostSpec, ResolutionPaymentSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

pub(crate) fn attached_controller_damage(amount: i64) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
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

pub(crate) fn attached_controller_damage_unless_paid(
    amount: i64,
    cost: ManaCostExpr,
) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::Fixed(cost),
                payer: TriggerPlayer::SubjectController,
                effect_on: crate::ResolutionPaymentOutcome::Declined,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage {
                player: TriggerPlayer::SubjectController,
                amount,
            },
        },
    )
}

pub(crate) fn opponent_subtype_controller_life(subtype: String, amount: i64) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: Some(TargetSpecPredicate::PermanentSubtype(subtype)),
            controller_scope: TriggerControllerScope::OpponentOfSourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        },
    )
}

pub(crate) fn opponent_subtype_controller_may_gain_life(
    subtype: String,
    amount: i64,
) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: Some(TargetSpecPredicate::PermanentSubtype(subtype)),
            controller_scope: TriggerControllerScope::OpponentOfSourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::MayGainLife {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        },
    )
}

pub(crate) fn source_tapped_controller_damage(amount: i64) -> AbilityAst {
    source_tapped_effect(EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::DealDamage {
            player: TriggerPlayer::AbilityController,
            amount,
        },
    })
}

pub(crate) fn source_tapped_effect(effect: EffectSpec) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effect,
    )
}

pub(crate) fn permanent_tap_put_counter(counter: crate::CounterKind, amount: u32) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::PutCounterOnSubject { counter, amount },
        },
    )
}

pub(crate) fn attached_permanent_tap_put_counter(
    counter: crate::CounterKind,
    amount: u32,
) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::PutCounterOnSubject { counter, amount },
        },
    )
}

pub(crate) fn source_tapped_controller_and_creatures_damage(amount: i64) -> AbilityAst {
    permanent_tap_effects(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            },
            EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                opponents_only: false,
                exclude_source: false,
                amount: crate::NumberExpr::Constant(amount),
                permanent_types: vec![crate::PermanentType::Creature],
                required_subtypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players: false,
            }),
        ],
    )
}

pub(crate) fn permanent_tap_or_nontap_activation_player_change(
    permanent_type: crate::PermanentType,
    controller_scope: TriggerControllerScope,
    subject: TriggerSubject,
    effect: TriggerEffect,
) -> AbilityAst {
    permanent_tap(
        TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
            additional_events: vec![TriggerEventKind::AbilityActivated],
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::DoesNotTapSource,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![permanent_type])),
            controller_scope,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        EffectSpec::TriggerPlayerChange { effect },
    )
}

fn permanent_tap(trigger: TriggerSpec, effect: EffectSpec) -> AbilityAst {
    permanent_tap_effects(trigger, vec![effect])
}

fn permanent_tap_effects(trigger: TriggerSpec, effects: Vec<EffectSpec>) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects,
        duration: None,
    }
}
