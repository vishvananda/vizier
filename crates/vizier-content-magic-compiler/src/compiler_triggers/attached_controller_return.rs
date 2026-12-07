//! The departed enchanted object's controller returns its Aura from the owner's graveyard.
use crate::{
    AbilityAst, AbilitySpec, AbilityZone, EffectPrimitive, EffectSpec, PermanentType,
    SourceMovement, SourceMovementObject, TriggerControllerScope, TriggerSubject,
    ZoneMoveDestination, ZoneMovePlacement,
};

fn effect() -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::MoveSource(SourceMovement {
        object: SourceMovementObject::ImmediateSuccessor {
            origin: vizier_rules::RegionKind::Graveyard,
        },
        optional: false,
        destination: ZoneMoveDestination::PlayerRegion {
            region: vizier_rules::RegionKind::Battlefield,
            player: crate::EffectPlayer::TriggerEventPlayer,
            placement: ZoneMovePlacement::Top,
        },
        followup: None,
    }))
}

pub(crate) fn return_attached_creature() -> (AbilityAst, &'static str, &'static str) {
    (
        super::event_ast::zone_change_effect_trigger_ast(
            super::event_ast::ZoneChangeTriggerParts {
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
            },
            None,
            effect(),
        ),
        "trigger.attached_departure_controller_returns_source",
        "trigger.attached_departure_controller_returns_source",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    (spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && spec.effects == [effect()]
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::AttachedObject
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any)
        .then(vizier_content_magic::attached_controller_return::program)
}
