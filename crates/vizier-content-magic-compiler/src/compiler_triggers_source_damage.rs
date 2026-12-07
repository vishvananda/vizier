use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerEffect,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_damage_player_counter(
    combat: bool,
    counter: crate::CounterKind,
    amount: u32,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::Damage,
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
            controller_scope: crate::TriggerControllerScope::Any,
            exclude_source: false,
            subject: if combat {
                TriggerSubject::SourceCombatDamage
            } else {
                TriggerSubject::Source
            },
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::PutCounterOnPlayer { counter, amount },
        }],
    )
}

pub(crate) fn colored_source_damage_controller_damage(color: crate::ManaColor) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: crate::TriggerEventKind::Damage,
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
            object_filter: Some(TargetSpecPredicate::SpellOrCreatureColor(color)),
            controller_scope: crate::TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamageEqualToCapturedDamage {
                player: TriggerPlayer::SubjectController,
            },
        }],
        duration: None,
    }
}
