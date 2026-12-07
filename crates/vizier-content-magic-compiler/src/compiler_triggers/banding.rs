use crate::{
    AbilityAst, EffectDuration, EffectSpec, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_attacks_bandmates_keyword(
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                observation_condition: None,
                event: TriggerEventKind::AttackersDeclared,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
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
            vec![EffectSpec::RelatedObjectsGainKeyword {
                keyword,
                selector: crate::RelatedObjectSetSelector {
                    subject: crate::EffectRecipient::Source,
                    relation: crate::ObjectRelationKind::CombatBandmate,
                    filters: Vec::new(),
                },
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "trigger.source_attacks_bandmates_keyword",
        "continuous.bandmates_grant_keyword_until_end_of_turn",
    )
}
