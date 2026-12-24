use crate::{AbilityZone, EffectSpec, TriggerSubject, ZoneMoveDestination};

pub(crate) fn optional(spec: &crate::AbilitySpec) -> Option<bool> {
    let trigger = spec.trigger.as_ref()?;
    (matches!(
        trigger.subject,
        TriggerSubject::AttachedObject | TriggerSubject::AttachedObjectMatching
    ) && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard))
    .then_some(())?;
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    let (optional, effect) = match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects,
        }) => {
            let [effect] = effects.as_slice() else {
                return None;
            };
            (true, effect.as_ref())
        }
        effect => (false, effect),
    };
    (effect == &source_return()).then_some(optional)
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    Some(vizier_content_magic::attached_source_return::program(
        optional(spec)?,
    ))
}

fn source_return() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
        object: crate::SourceMovementObject::Source,
        optional: false,
        destination: ZoneMoveDestination::OwnerHand,
        followup: None,
    }))
}
