use crate::{
    AbilitySpec, AbilityZone, EffectSpec, TriggerControllerScope, ZoneMoveDestination,
    ZoneMovePlacement,
};
use vizier_rules::{Program, RegionKind};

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
