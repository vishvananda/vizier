//! Split a shared upkeep and attached-land tap counter trigger into two events.

#[cfg(test)]
use crate::{AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind};

#[cfg(test)]
type Parsed = (AbilityAst, &'static str, &'static str);

#[cfg(test)]
pub(crate) fn upkeep_and_attached_tap(effect: EffectSpec) -> Vec<Parsed> {
    let upkeep = crate::ability_spec::step_trigger_ast(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
        effect.clone(),
    );
    vec![
        (
            upkeep,
            "trigger.upkeep_remove_counter_from_aura",
            "trigger.upkeep_source_counter_removal",
        ),
        tap_trigger(effect),
    ]
}

#[cfg(test)]
fn tap_trigger(effect: EffectSpec) -> Parsed {
    (
        crate::ability_spec::trigger_ast(attached_land_tap_trigger(), vec![effect]),
        "trigger.attached_land_tap_remove_counter_from_aura",
        "trigger.attached_land_tap_source_counter_removal",
    )
}

#[cfg(test)]
fn attached_land_tap_trigger() -> crate::TriggerSpec {
    crate::TriggerSpec {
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
        object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Land,
        ])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: crate::TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn upkeep_and_attached_land_tap_remove_separate_source_counters() {
        let parsed = upkeep_and_attached_tap(EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Ore,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        });
        assert_eq!(parsed.len(), 2);

        let upkeep = crate::AbilitySpec::from_ast(&parsed[0].0);
        let upkeep_trigger = upkeep.trigger.expect("upkeep trigger");
        assert_eq!(upkeep_trigger.event, TriggerEventKind::StepOrPhase);
        assert_eq!(upkeep_trigger.step, Some(crate::TriggerStep::Upkeep));
        assert_eq!(
            upkeep_trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            upkeep.effects,
            [EffectSpec::ChangeSourceCounters {
                counter: crate::CounterKind::Ore,
                amount: crate::ResolutionNumberExpression::Constant(-1),
                maximum: None,
            }]
        );

        let tapped = crate::AbilitySpec::from_ast(&parsed[1].0);
        let tapped_trigger = tapped.trigger.expect("attached-land tap trigger");
        assert_eq!(tapped_trigger.event, TriggerEventKind::PermanentTapped);
        assert_eq!(
            tapped_trigger.subject,
            crate::TriggerSubject::AttachedObject
        );
        assert_eq!(tapped_trigger.controller_scope, TriggerControllerScope::Any);
        assert_eq!(
            tapped_trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Land,
            ]))
        );
    }
}
