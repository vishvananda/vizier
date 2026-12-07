use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecControllerRelation, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn enchanted_combat_delayed_destroy() -> (AbilityAst, &'static str, &'static str) {
    let (ast, _, _) = super::combat_relation::combat_relation_delayed_destroy(
        TriggerSubject::AttachedObject,
        TargetSpecPredicate::CreatureToughnessAtMost {
            maximum: 3,
            controller: TargetSpecControllerRelation::Any,
        },
    );
    (
        ast,
        "trigger.enchanted_combat_delayed_destroy",
        "trigger.combat_delayed_destroy_counter",
    )
}

pub(crate) fn source_attacks_schedule_sacrifice() -> AbilityAst {
    source_combat_schedule_sacrifice(TriggerEventKind::AttackersDeclared, Vec::new())
}

pub(crate) fn source_combat_schedule_sacrifice(
    event: TriggerEventKind,
    additional_events: Vec<TriggerEventKind>,
) -> AbilityAst {
    let mut trigger = super::source_attack_draw::source_attack_trigger();
    trigger.event = event;
    trigger.additional_events = additional_events;
    trigger.controller_scope = TriggerControllerScope::Any;
    crate::ability_spec::trigger_ast(
        trigger,
        vec![EffectSpec::ScheduleEffect {
            boundary: vizier_rules::ScheduleBoundaryKind::any(
                vizier_rules::ScheduleStep::EndOfCombat,
            ),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::SacrificeByAbilityController,
            },
        }],
    )
}

pub(crate) fn source_attacks_or_blocks_schedule_sacrifice_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let boundary = vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat);
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                additional_events: vec![TriggerEventKind::BecomesBlocking],
                step: None,
                source_tap_condition: SourceTapCondition::Any,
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
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![
                EffectSpec::ScheduleEffect {
                    unless_paid: None,
                    boundary,
                    effect: crate::ScheduledPayload::Resolve(Box::new(
                        EffectSpec::TriggerPlayerChange {
                            effect: TriggerEffect::DealDamage {
                                player: TriggerPlayer::AbilityController,
                                amount,
                            },
                        },
                    )),
                },
                EffectSpec::ScheduleEffect {
                    boundary,
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::SacrificeByAbilityController,
                    },
                },
            ],
        ),
        "trigger.combat_source_sacrifice_damage",
        "trigger.combat_delayed_source_sacrifice_damage",
    )
}

pub(crate) fn is_source_sacrifice_damage_pair(
    effects: &[EffectSpec],
) -> Option<(vizier_rules::ScheduleBoundaryKind, i64)> {
    let [
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
        EffectSpec::ScheduleEffect {
            boundary: sacrifice_boundary,
            unless_paid: None,
            effect:
                crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::SacrificeByAbilityController,
                },
        },
    ] = effects
    else {
        return None;
    };
    if boundary != sacrifice_boundary {
        return None;
    }
    let EffectSpec::TriggerPlayerChange {
        effect:
            TriggerEffect::DealDamage {
                player: TriggerPlayer::AbilityController,
                amount,
            },
    } = effect.as_ref()
    else {
        return None;
    };
    (*amount > 0).then_some((*boundary, *amount))
}
