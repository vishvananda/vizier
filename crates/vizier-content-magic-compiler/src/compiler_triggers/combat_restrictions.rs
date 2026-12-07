use crate::ability_spec::{trigger_ast, trigger_ast_with_duration};
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, PermanentType, SourceTapCondition,
    TargetSpecPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn combat_block_cant_attack_next_turn() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::CombatBlock,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::CombatBlocker,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        trigger_ast(
            trigger,
            vec![EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary: vizier_rules::ScheduleBoundaryKind::any(
                    vizier_rules::ScheduleStep::Upkeep,
                ),
                effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::CantAttack,
                    recipient: EffectRecipient::Target,
                    duration: EffectDuration::UntilEndOfTurn,
                })),
            }],
        ),
        "trigger.combat_block_cant_attack_next_turn",
        "turn.combat_block_cant_attack_next_turn",
    )
}

pub(crate) fn source_blocks_remove_defender() -> (AbilityAst, &'static str, &'static str) {
    (
        trigger_ast_with_duration(
            TriggerSpec {
                event: TriggerEventKind::BecomesBlocking,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: TriggerActivationCostFilter::Any,
                activation_kind_filter: TriggerActivationKindFilter::Any,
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
            vec![EffectSpec::RemoveKeyword {
                keyword: crate::GrantedKeyword::Defender,
                recipient: EffectRecipient::Source,
            }],
            None,
        ),
        "trigger.source_blocks_remove_defender",
        "continuous.source_remove_defender",
    )
}
