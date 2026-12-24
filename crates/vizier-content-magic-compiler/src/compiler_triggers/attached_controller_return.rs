//! The departed enchanted object's controller returns its Aura from the owner's graveyard.
use crate::{
    AbilitySpec, AbilityZone, EffectPrimitive, EffectSpec, SourceMovement, SourceMovementObject,
    TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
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
