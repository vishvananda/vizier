use crate::{
    AbilityAst, AbilityZone, EffectSpec, ResolutionPaymentSpec, ResolutionSacrificeSpec,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEffect, TriggerSpec,
    TriggerSubject,
};

pub(super) struct ZoneChangeTriggerParts {
    pub(super) from_zone: Option<AbilityZone>,
    pub(super) to_zone: Option<AbilityZone>,
    pub(super) zone_change_reason: crate::ZoneChangeReasonFilter,
    pub(super) permanent_types: Vec<crate::PermanentType>,
    pub(super) controller_scope: TriggerControllerScope,
    pub(super) exclude_source: bool,
    pub(super) subject: TriggerSubject,
}

pub(super) fn zone_change_trigger_ast(
    parts: ZoneChangeTriggerParts,
    resolution_payment: Option<ResolutionPaymentSpec>,
    effect: TriggerEffect,
) -> AbilityAst {
    zone_change_effect_trigger_ast(
        parts,
        resolution_payment,
        EffectSpec::TriggerPlayerChange { effect },
    )
}

pub(super) fn zone_change_effect_trigger_ast(
    parts: ZoneChangeTriggerParts,
    resolution_payment: Option<ResolutionPaymentSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    zone_change_effects_trigger_ast(parts, resolution_payment, vec![effect])
}

pub(super) fn zone_change_effects_trigger_ast(
    parts: ZoneChangeTriggerParts,
    resolution_payment: Option<ResolutionPaymentSpec>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: parts.from_zone,
            to_zone: parts.to_zone,
            zone_change_reason: parts.zone_change_reason,
            object_filter: (!parts.permanent_types.is_empty())
                .then_some(TargetSpecPredicate::PermanentTypes(parts.permanent_types)),
            controller_scope: parts.controller_scope,
            exclude_source: parts.exclude_source,
            subject: parts.subject,
            resolution_payment,
            resolution_sacrifice: None,
        },
        effects,
    )
}

pub(super) fn zone_change_sacrifice_trigger_ast(
    parts: ZoneChangeTriggerParts,
    sacrifice: ResolutionSacrificeSpec,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: parts.from_zone,
            to_zone: parts.to_zone,
            zone_change_reason: parts.zone_change_reason,
            object_filter: Some(TargetSpecPredicate::PermanentTypes(parts.permanent_types)),
            controller_scope: parts.controller_scope,
            exclude_source: parts.exclude_source,
            subject: parts.subject,
            resolution_payment: None,
            resolution_sacrifice: Some(sacrifice),
        },
        Vec::new(),
    )
}

pub(crate) fn source_zone_change_effect_ast(
    from_zone: Option<AbilityZone>,
    to_zone: Option<AbilityZone>,
    effect: EffectSpec,
) -> AbilityAst {
    source_zone_change_effects_ast(from_zone, to_zone, vec![effect])
}

pub(crate) fn source_zone_change_effects_ast(
    from_zone: Option<AbilityZone>,
    to_zone: Option<AbilityZone>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    zone_change_effects_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone,
            to_zone,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: Vec::new(),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
        },
        None,
        effects,
    )
}

pub(crate) fn source_death_trigger_ast(effect: EffectSpec) -> AbilityAst {
    source_zone_change_effect_ast(
        Some(AbilityZone::Battlefield),
        Some(AbilityZone::Graveyard),
        effect,
    )
}

pub(crate) fn damage_trigger_ast(
    subject: TriggerSubject,
    object_filter: Option<TargetSpecPredicate>,
    effect: EffectSpec,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::Damage,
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
            object_filter,
            controller_scope: if subject == TriggerSubject::AttachedCreatureCombatDamage {
                TriggerControllerScope::SourceController
            } else {
                TriggerControllerScope::Any
            },
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![effect],
    )
}
