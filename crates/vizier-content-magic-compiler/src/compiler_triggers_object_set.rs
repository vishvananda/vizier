use crate::{
    AbilityAst, AbilityKind, AbilityZone, EffectCondition, EffectRecipient, EffectSpec,
    ObjectSetSelector, PermanentType, SourceTapCondition, TriggerControllerScope, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn attack_declaration_destroy(
    excluded_subtype: String,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: crate::TriggerEventKind::AttackersDeclared,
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
                    controller: Some(EffectRecipient::ActivePlayer),
                    owner: None,
                    required_subtypes: Vec::new(),
                    excluded_subtypes: vec![excluded_subtype],
                    excluded_keywords: Vec::new(),
                    nontoken: false,
                    tapped: Some(false),
                    tap_history: crate::ObjectSetTapHistory::Any,
                    original_expansion: None,
                    exclude_source: false,
                },
                conditions: vec![
                    EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                        player: EffectRecipient::ActivePlayer,
                    },
                    EffectCondition::ObjectDidNotAttackThisTurn,
                ],
                regeneration_allowed: true,
            }],
            duration: None,
        },
        "trigger.attackers_declared_object_set_destroy",
        "combat.attackers_declared_object_set_destroy",
    )
}

pub(crate) fn source_dies_destroy_tapped_payment(subtype: String) -> AbilityAst {
    super::source_death_trigger_ast(EffectSpec::DestroyObjectSet {
        method: crate::ObjectSetDestruction::Immediate,
        selector: ObjectSetSelector {
            color: None,
            color_negated: false,
            region: vizier_rules::RegionKind::Battlefield,
            region_owner: None,
            permanent_types: Vec::new(),
            controller: None,
            owner: None,
            required_subtypes: vec![subtype],
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            nontoken: false,
            tapped: None,
            tap_history: crate::ObjectSetTapHistory::ForAbilityThisTurn,
            original_expansion: None,
            exclude_source: false,
        },
        conditions: Vec::new(),
        regeneration_allowed: true,
    })
}

/// Keep the declared attackers separate from the current battlefield selection.
pub(crate) fn lower_attackers_declared_object_set_destroy(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Triggered
        || spec.active_zones != [AbilityZone::Battlefield]
        || !spec.targets.is_empty()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::AttackersDeclared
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
    crate::compiler_schedule::observed_attack_group_destroy_program(
        selector,
        conditions,
        *regeneration_allowed,
    )
}
