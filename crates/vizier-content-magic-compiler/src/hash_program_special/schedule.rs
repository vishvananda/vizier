use super::super::{
    CanonicalHasher, hash_effect_recipient, hash_effect_spec, hash_schedule_boundary_kind,
};
use super::{
    hash_effect_condition, hash_object_set_destroy, hash_object_set_selector,
    hash_zone_move_destination,
};
use crate::semantic_tag::turns::{
    EFFECT_CONDITIONAL, EFFECT_CONDITIONAL_RESOLUTION_OBJECT_SUBTYPE,
    EFFECT_SCHEDULE_CONTROLLED_TARGET_SACRIFICE, EFFECT_SCHEDULE_EFFECT,
    EFFECT_SCHEDULE_EFFECT_UNLESS_PAID, EFFECT_SCHEDULE_OBJECT_SET_DESTROY,
    EFFECT_SCHEDULE_SOURCE_DESTROY, EFFECT_SCHEDULE_SOURCE_MOVE, EFFECT_SCHEDULE_SOURCE_SACRIFICE,
    EFFECT_SCHEDULE_TARGET_SACRIFICE,
};
use crate::{EffectRecipient, ObjectSetDestruction, ScheduledObjectAction, ScheduledPayload};
use vizier_rules::ScheduleBoundaryKind;

pub(in super::super) fn hash_schedule_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::ScheduleEffect {
            boundary,
            unless_paid,
            effect: ScheduledPayload::CapturedObject { subject, action },
        } => hash_scheduled_object(hash, *boundary, *unless_paid, *subject, action),
        crate::EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: ScheduledPayload::Resolve(effect),
        } => {
            hash.tag(EFFECT_SCHEDULE_EFFECT);
            hash_schedule_boundary_kind(hash, *boundary);
            hash_effect_spec(hash, effect);
        }
        crate::EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: Some((player, cost)),
            effect: ScheduledPayload::Resolve(effect),
        } => {
            hash.tag(EFFECT_SCHEDULE_EFFECT_UNLESS_PAID);
            hash_schedule_boundary_kind(hash, *boundary);
            hash_effect_recipient(hash, *player);
            hash.u32(*cost);
            hash_effect_spec(hash, effect);
        }
        crate::EffectSpec::DestroyObjectSet {
            method,
            selector,
            conditions,
            regeneration_allowed,
        } => match method {
            ObjectSetDestruction::Immediate => {
                hash.tag(crate::semantic_tag::objects::EFFECT_DESTROY_OBJECT_SET);
                hash_object_set_destroy(hash, selector, conditions, *regeneration_allowed);
            }
            ObjectSetDestruction::Scheduled(boundary) => {
                hash.tag(EFFECT_SCHEDULE_OBJECT_SET_DESTROY);
                hash_schedule_boundary_kind(hash, *boundary);
                hash_object_set_destroy(hash, selector, conditions, *regeneration_allowed);
            }
            ObjectSetDestruction::UncalledCoinTails => {
                hash.extended_tag(crate::semantic_tag::procedures::EFFECT_UNCALLED_OBJECT_COINS);
                hash_object_set_selector(hash, selector);
                hash.bool(*regeneration_allowed);
            }
        },
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::ResolutionObjectHasSubtype(subtype),
            effect,
            otherwise: None,
        } => {
            // Keep the admitted contract's identity after moving the predicate.
            hash.tag(EFFECT_CONDITIONAL_RESOLUTION_OBJECT_SUBTYPE);
            hash.bytes(subtype.as_bytes());
            hash_effect_spec(hash, effect);
        }
        crate::EffectSpec::Conditional {
            condition,
            effect,
            otherwise,
        } => {
            hash.tag(EFFECT_CONDITIONAL);
            hash_effect_condition(hash, condition);
            hash_effect_spec(hash, effect);
            hash.bool(otherwise.is_some());
            if let Some(effect) = otherwise {
                hash_effect_spec(hash, effect);
            }
        }
        _ => return false,
    }
    true
}

fn hash_scheduled_object(
    hash: &mut CanonicalHasher,
    boundary: ScheduleBoundaryKind,
    unless_paid: Option<(EffectRecipient, u32)>,
    subject: EffectRecipient,
    action: &ScheduledObjectAction,
) {
    use EffectRecipient::{Source, Target};
    use ScheduledObjectAction::{
        Destroy, Move, SacrificeByAbilityController, SacrificeByObjectController,
    };

    match (unless_paid, subject, action) {
        (None, Source, Destroy { condition: None }) => hash.tag(EFFECT_SCHEDULE_SOURCE_DESTROY),
        (None, Source, SacrificeByObjectController) => hash.tag(EFFECT_SCHEDULE_SOURCE_SACRIFICE),
        (None, Source, Move(_)) => hash.tag(EFFECT_SCHEDULE_SOURCE_MOVE),
        (None, Target, Destroy { .. }) => hash.tag(62),
        (None, Target, SacrificeByObjectController) => hash.tag(EFFECT_SCHEDULE_TARGET_SACRIFICE),
        (None, Target, SacrificeByAbilityController) => crate::semantic_tag::hash_extended_tag(
            hash,
            EFFECT_SCHEDULE_CONTROLLED_TARGET_SACRIFICE,
        ),
        _ => {
            // Source-level fingerprints can be computed before an ability is admitted.
            hash.bytes(b"effect.scheduled-captured-object-v1");
            hash_effect_recipient(hash, subject);
            hash.bool(unless_paid.is_some());
            if let Some((payer, cost)) = unless_paid {
                hash_effect_recipient(hash, payer);
                hash.u32(cost);
            }
            hash.tag(match action {
                Destroy { .. } => 1,
                SacrificeByObjectController => 2,
                SacrificeByAbilityController => 3,
                Move(_) => 4,
            });
        }
    }
    hash_schedule_boundary_kind(hash, boundary);
    match action {
        Destroy {
            condition: Some(condition),
        } => {
            hash.tag(1);
            hash_effect_condition(hash, condition);
        }
        Move(destination) => hash_zone_move_destination(hash, *destination),
        Destroy { condition: None }
        | SacrificeByObjectController
        | SacrificeByAbilityController => {}
    }
}
