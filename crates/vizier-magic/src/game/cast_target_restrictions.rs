//! Restrictions on announcing spell targets do not constrain resolution or attachments.
use super::super::in_flight::InFlightSubject;
use crate::state::{ObjectRole, StackChoices, TargetRef};
use crate::{MagicEngine, PendingTargetGroup, Target};
use vizier_content_magic::CardCastingRestriction;
use vizier_core::{CardDefId, ObjectId, PlayerId};

impl MagicEngine {
    pub(in crate::game) fn has_target_flash(&self, definition: CardDefId) -> bool {
        self.pack.has_casting_restriction(
            definition,
            CardCastingRestriction::FlashIfTargetsControlledPermanent,
        )
    }
}

/// A conditional permission can start a proposal (601.3b). Only constrain
/// its target when that permission is necessary. A spell already on the
/// stack keeps the printed target restriction at resolution (608.2b).
fn needs_target_flash(
    engine: &MagicEngine,
    subject: InFlightSubject,
    caster: PlayerId,
    definition: CardDefId,
) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    engine.has_target_flash(definition)
        && engine
            .state
            .objects()
            .get(object)
            .is_some_and(|value| matches!(&value.role, ObjectRole::ZoneCard))
        && !engine.sorcery_timing(caster)
        && !engine.selected_cast_is_instant(object, definition, None)
        && crate::game::resolution_evaluation::draw_cast::cast_context(engine, object, caster)
            .is_none()
        && crate::game::delayed_free_cast::cast_context(engine, object, caster).is_none()
        && crate::game::cascade::cast_context(engine, object, caster).is_none()
        && !engine.flash_permitted(caster, object, None)
}

fn controlled_permanent(engine: &MagicEngine, caster: PlayerId, object: ObjectId) -> bool {
    engine.state.objects().get(object).is_some_and(|value| {
        matches!(&value.role, ObjectRole::Permanent(_)) && engine.controller(object) == Some(caster)
    })
}

/// Check the announced choices before payment can change the battlefield.
pub(super) fn timing_allows(
    engine: &MagicEngine,
    subject: InFlightSubject,
    caster: PlayerId,
    choices: &StackChoices,
) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return true;
    };
    let Some(definition) = engine.card_definition(object) else {
        return false;
    };
    if !needs_target_flash(engine, subject, caster, definition) {
        return true;
    }
    choices.target_groups.iter().any(|group| {
        group.targets.iter().any(|target| {
            matches!(target, TargetRef::Object(id) if controlled_permanent(engine, caster, *id))
        })
    })
}

pub(super) fn filter(
    engine: &MagicEngine,
    subject: InFlightSubject,
    caster: PlayerId,
    groups: &mut [PendingTargetGroup],
) {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return;
    };
    let Some(definition) = engine.card_definition(object) else {
        return;
    };
    let Some(card) = engine.pack.get(definition) else {
        return;
    };
    if card.casting_restrictions.is_empty() {
        return;
    }
    if needs_target_flash(engine, subject, caster, definition) {
        for group in groups.iter_mut() {
            group.legal_targets.retain(|candidate| {
                matches!(candidate, Target::Object(id) if controlled_permanent(engine, caster, *id))
            });
        }
    }
    // The creature form is on an Aura of a creature only, so its untapped
    // permanent targets are its untapped creature targets.
    if ![
        CardCastingRestriction::NoUntappedPermanentTargets,
        CardCastingRestriction::NoUntappedCreatureTargets,
    ]
    .into_iter()
    .any(|restriction| card.casting_restrictions.contains(&restriction))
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
