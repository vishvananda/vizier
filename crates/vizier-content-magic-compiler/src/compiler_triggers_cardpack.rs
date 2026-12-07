//! Trigger grammars added with reusable card-packet actions.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, ResolutionPaymentCostSpec,
    ResolutionPaymentSpec, SourceTapCondition, TargetSpecPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerPlayer, TriggerSpec, TriggerStep,
    TriggerSubject,
};

pub(crate) fn any_player_sacrifice_or_damage(
    count: u16,
    damage: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::Source;
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::AnyPlayerMaySacrificePermanentsOrTakeDamage {
                permanent_type: PermanentType::Land,
                count,
                damage,
            }],
            duration: None,
        },
        "trigger.each_upkeep_any_player_sacrifice_or_damage",
        "trigger.any_player_sacrifice_lands_or_damage",
    )
}

pub(crate) fn life_loss_sacrifice_unless_discard() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::LifeChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: TriggerActivationCostFilter::Any,
                activation_kind_filter: TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: Some(ResolutionPaymentSpec {
                    cost: ResolutionPaymentCostSpec::DiscardCards { count: 1 },
                    payer: TriggerPlayer::AbilityController,
                    effect_on: crate::ResolutionPaymentOutcome::Declined,
                    repetition: crate::ResolutionPaymentRepetition::ForEachLifeLost,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                resolution_sacrifice: Some(crate::ResolutionSacrificeSpec {
                    unless_opponent_counters: None,
                    predicate: TargetSpecPredicate::PermanentTypes(PermanentType::ALL.to_vec()),
                    controller: TriggerPlayer::AbilityController,
                    chooser: crate::ResolutionSacrificeChooser::Controller,
                    exclude_source: true,
                    source_only: false,
                    minimum: 1,
                    effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
                }),
            },
            Vec::new(),
        ),
        "trigger.life_loss_sacrifice_unless_discard",
        "trigger.life_loss_sacrifice_unless_discard",
    )
}
