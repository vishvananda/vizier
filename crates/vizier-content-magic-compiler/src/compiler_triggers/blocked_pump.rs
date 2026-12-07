//! A single becomes-blocked event, independent of the number of blockers.
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_becomes_blocked_pump(
    power: NumberExpr,
    toughness: NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_pump(
            TriggerEventKind::BecomesBlocked,
            Vec::new(),
            power,
            toughness,
        ),
        "trigger.source_becomes_blocked_pump",
        "modify.source_power_toughness_becomes_blocked_eot",
    )
}

pub(crate) fn source_blocks_pump(
    power: NumberExpr,
    toughness: NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_pump(
            TriggerEventKind::BecomesBlocking,
            Vec::new(),
            power,
            toughness,
        ),
        "trigger.source_blocks_pump",
        "modify.source_power_toughness_blocks_eot",
    )
}

pub(super) fn source_pump(
    event: TriggerEventKind,
    additional_events: Vec<TriggerEventKind>,
    power: NumberExpr,
    toughness: NumberExpr,
) -> AbilityAst {
    crate::ability_spec::trigger_ast_with_duration(
        TriggerSpec {
            event,
            additional_events,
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
        vec![EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Source,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    )
}

#[cfg(test)]
pub(crate) mod tests;
