//! End-step triggers whose subject is the source permanent itself.

use crate::{
    AbilityAst, AbilityKind, AbilityZone, EffectCondition, EffectSpec, ObjectSetSelector,
    PermanentType, SourceTapCondition, TriggerConditionSpec, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn damage_unless_source_acquired(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::ObjectDidNotAttackThisTurn,
    ]));
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageUnlessSourceAcquiredThisTurn { amount },
            }],
        ),
        "trigger.controller_end_step_source_history_damage",
        "trigger.end_step_composed_source_condition",
    )
}

pub(crate) fn destroy_eligible_untapped_nonattackers() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::End),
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
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::DestroyObjectSet {
                method: crate::ObjectSetDestruction::Immediate,
                selector: ObjectSetSelector {
                    color: None,
                    color_negated: false,
                    region: vizier_rules::RegionKind::Battlefield,
                    region_owner: None,
                    permanent_types: vec![PermanentType::Creature],
                    controller: None,
                    owner: None,
                    required_subtypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    nontoken: false,
                    original_expansion: None,
                    exclude_source: false,
                    tapped: Some(false),
                    tap_history: crate::ObjectSetTapHistory::Any,
                },
                conditions: vec![
                    EffectCondition::ObjectCouldAttackThisTurn,
                    EffectCondition::ObjectDidNotAttackThisTurn,
                ],
                regeneration_allowed: true,
            }],
            duration: None,
        },
        "trigger.end_step_object_set_destroy",
        "trigger.end_step_untapped_creatures_destroy",
    )
}

pub(crate) fn sacrifice_if_no_permanents(
    kind: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::NoPermanents {
        permanent_types: vec![kind],
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "trigger.end_step_no_permanents_sacrifice_source",
        "trigger.end_step_intervening_condition",
    )
}

pub(crate) fn opponent_damage_counter() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                additional_events: Vec::new(),
                step: Some(TriggerStep::End),
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(TriggerConditionSpec::All(vec![
                    EffectCondition::ObjectDealtDamageToOpponentThisTurn,
                ])),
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
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutPlusOneCounterOnSource,
            }],
        ),
        "trigger.end_step_source_damage_counter",
        "trigger.end_step_source_damage_counter",
    )
}

pub(crate) fn lower_object_set_destroy(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Triggered
        || spec.active_zones != [AbilityZone::Battlefield]
        || !spec.targets.is_empty()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || trigger.resolution_payment.is_some()
        || trigger.resolution_sacrifice.is_some()
    {
        return None;
    }
    let [
        EffectSpec::DestroyObjectSet {
            method: crate::ObjectSetDestruction::Immediate,
            selector,
            conditions,
            regeneration_allowed,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    crate::compiler_schedule::end_step_object_set_destroy_program(
        selector,
        conditions,
        *regeneration_allowed,
    )
}
