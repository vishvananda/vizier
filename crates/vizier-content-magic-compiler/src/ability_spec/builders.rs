use super::{
    AbilityAst, EffectDuration, EffectSpec, SourceTapCondition, TargetSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};
#[cfg(test)]
use super::{ActivationSpec, ActivationTiming, ManaColor, ManaCostExpr};

pub(crate) fn step_trigger_ast(
    step: TriggerStep,
    controller_scope: TriggerControllerScope,
    source_tap_condition: SourceTapCondition,
    effect: EffectSpec,
) -> AbilityAst {
    trigger_ast(
        step_trigger_spec(step, controller_scope, source_tap_condition),
        vec![effect],
    )
}

pub(crate) fn trigger_ast(trigger: TriggerSpec, effects: Vec<EffectSpec>) -> AbilityAst {
    trigger_ast_with_targets(trigger, Vec::new(), effects)
}

pub(crate) fn trigger_ast_with_targets(
    trigger: TriggerSpec,
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets,
        mode_choice: None,
        effects,
        duration: None,
    }
}

pub(crate) fn step_trigger_spec(
    step: TriggerStep,
    controller_scope: TriggerControllerScope,
    source_tap_condition: SourceTapCondition,
) -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::StepOrPhase,
        additional_events: Vec::new(),
        step: Some(step),
        source_tap_condition,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

#[cfg(test)]
pub(crate) fn activation(
    mana_cost: Option<ManaCostExpr>,
    taps_source: bool,
    sacrifices_source: bool,
    mana_ability: bool,
    mana_kind_choices: Vec<ManaColor>,
) -> ActivationSpec {
    ActivationSpec {
        loyalty_cost: None,
        mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source,
        untaps_source: false,
        active_zones: None,
        source_disposition: if sacrifices_source {
            crate::ActivationSourceDisposition::Sacrifice
        } else {
            crate::ActivationSourceDisposition::None
        },
        source_counter_cost: None,
        mana_ability,
        notes_mana_kind_slot: None,
        mana_kind_choices,
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        graveyard_subtype: None,
        tracking: crate::ActivationTracking::None,
        authority: crate::ActivationAuthority::Controller,
        equip: false,
        resolution_payment: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
    }
}

pub(crate) fn static_effect_ast(effect: EffectSpec) -> AbilityAst {
    static_effect_ast_with_zones(effect, vec![crate::AbilityZone::Battlefield])
}

pub(crate) fn static_effect_ast_with_zones(
    effect: EffectSpec,
    active_zones: Vec<crate::AbilityZone>,
) -> AbilityAst {
    AbilityAst::StaticEffects {
        active_zones,
        effects: vec![effect],
        duration: Some(EffectDuration::WhileSource),
    }
}

pub(crate) fn one(predicate: TargetSpecPredicate) -> TargetSpec {
    TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: super::TargetChooser::AbilityController,
    }
}
