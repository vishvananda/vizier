//! Delayed return and reattachment for an Aura that returns its enchanted creature.

use super::{DelayedTiming, ScheduledAction, ScheduledLink, ScheduledPlan};
use crate::{AbilityKind, AbilitySpec, EffectSpec, ZoneMoveDestination};
use vizier_rules::ScheduleBoundaryKind;

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.subject == crate::TriggerSubject::AttachedObject
                && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
        })
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
            object: 0,
            destination:
                ZoneMoveDestination::OwnerRegion {
                    region: vizier_rules::RegionKind::Battlefield,
                    placement: crate::ZoneMovePlacement::Top,
                },
            entry: None,
        }),
        EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: None,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if **effect
        != EffectSpec::AuraReturn(
            vizier_rules::AttachedAuraReturnKind::SourceAuraToBattlefieldAttached,
        )
        || *boundary != ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)
    {
        return None;
    }

    let primary = vizier_content_magic::delayed_aura_return::primary_program();

    let link = ScheduledLink {
        timing: DelayedTiming::Boundary(*boundary),
        action: ScheduledAction::Effect(effect.as_ref().clone()),
        followup: None,
    };
    let delayed_continuous =
        crate::compiler_continuous_effect::contributions(&super::super::linked_spec(&link));
    Some(ScheduledPlan {
        primary,
        linked: link,
        continuous_programs: delayed_continuous,
    })
}
