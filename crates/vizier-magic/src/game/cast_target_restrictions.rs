//! Restrictions on announcing spell targets do not constrain resolution or attachments.
use super::super::in_flight::InFlightSubject;
use crate::state::ObjectRole;
use crate::{MagicEngine, PendingTargetGroup, Target};
use vizier_content_magic::CardCastingRestriction;

pub(super) fn filter(
    engine: &MagicEngine,
    subject: InFlightSubject,
    groups: &mut [PendingTargetGroup],
) {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return;
    };
    let Some(definition) = engine.card_definition(object) else {
        return;
    };
    // The creature form is on an Aura of a creature only, so its untapped
    // permanent targets are its untapped creature targets.
    if ![
        CardCastingRestriction::NoUntappedPermanentTargets,
        CardCastingRestriction::NoUntappedCreatureTargets,
    ]
    .into_iter()
    .any(|restriction| engine.pack.has_casting_restriction(definition, restriction))
    {
        return;
    }
    for group in groups {
        group.legal_targets.retain(|target| {
            match target {
            Target::Object(object) => !engine.state.objects().get(*object).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.tapped)
            }),
            Target::Player(_) => true,
        }
        });
    }
}
