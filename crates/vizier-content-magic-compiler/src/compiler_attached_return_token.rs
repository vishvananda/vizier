//! Compose an attached-object source return with its token creation.
use crate::{AbilityKind, AbilitySpec, EffectSpec, PermanentType, SourceMovementObject};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter
            != Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
    {
        return None;
    }
    let [return_source, EffectSpec::CreateToken { count, .. }] = spec.effects.as_slice() else {
        return None;
    };
    if return_source != &source_return() || count != &crate::ResolutionNumberExpression::Constant(1)
    {
        return None;
    }

    Some(vizier_content_magic::attached_source_return::token_program())
}

fn source_return() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
        object: SourceMovementObject::Source,
        optional: false,
        destination: crate::ZoneMoveDestination::OwnerHand,
        followup: None,
    }))
}
