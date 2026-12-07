use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

/// Construct the same typed melee trigger for Oracle and local keyword sources.
#[must_use]
pub fn melee_keyword() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::AttackersDeclared,
            additional_events: Vec::new(),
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
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Pump {
            power: NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat),
            toughness: NumberExpr::Extension(
                crate::NumberQuery::ControllerOpponentsAttackedThisCombat,
            ),
            recipient: EffectRecipient::Source,
        }],
        duration: Some(EffectDuration::UntilEndOfTurn),
    }
}

pub(crate) fn grant(
    selector: crate::StaticPermanentSelector,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(melee_keyword()),
            granted_syntax: "keyword.opponents_attacked_pump",
            granted_mechanic: "keyword.opponents_attacked_pump",
            granted_ability_ordinal: 0,
        },
        "static.grant_melee",
        "continuous.grant_ability",
    )
}

#[cfg(test)]
pub(crate) mod tests;
