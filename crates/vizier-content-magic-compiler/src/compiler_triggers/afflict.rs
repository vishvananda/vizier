//! Afflict is one becomes-blocked trigger per instance, not per blocker.
use crate::{AbilityAst, EffectSpec, TriggerEffect, TriggerEventKind, TriggerPlayer};

pub(crate) fn afflict(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::TriggerSpec {
        event: TriggerEventKind::BecomesBlocked,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::Any,
        exclude_source: false,
        subject: crate::TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::DefendingPlayer,
                    amount,
                },
            }],
        ),
        "keyword.blocked_defender_life_loss",
        "keyword.blocked_defender_life_loss",
    )
}

#[cfg(test)]
pub(crate) mod tests;
