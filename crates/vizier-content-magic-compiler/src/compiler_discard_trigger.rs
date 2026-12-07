use crate::{
    AbilityAst, AbilitySpec, AbilityZone, EffectDuration, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerSpec, TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{Program, RegionKind};

pub(super) fn exile_discarded_card() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(controller_discards(), vec![exile_effect()]),
        "trigger.discard_exile",
        "zone.discard_exile",
    )
}

pub(super) fn source_modifier(effect: EffectSpec) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            controller_discards(),
            vec![effect],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "trigger.controller_discards_source_pump",
        "trigger.controller_discards_source_pump",
    )
}

fn controller_discards() -> TriggerSpec {
    TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: Some(AbilityZone::Hand),
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Discard,
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

fn exile_effect() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
        entry: None,
        object: 0,
        destination: ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        },
    })
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Hand)
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Discard
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || spec.effects != [exile_effect()]
    {
        return None;
    }
    Some(vizier_content_magic::discarded_card_exile::program())
}
