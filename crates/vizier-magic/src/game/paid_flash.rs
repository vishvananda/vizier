//! Optional mana-for-flash uses the existing per-ability casting election and atomic payment.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;
use std::borrow::Cow;
use vizier_content_magic::{AbilityDefId, AdditionalCostDefinition, FaceDefId, ManaCostExpr};
use vizier_core::ObjectId;
impl MagicEngine {
    /// Whether an effect gives this card flash (rules 613.1f and 702.8a). A
    /// printed flash is a fact of the face that is cast, which the timing
    /// check reads by itself.
    pub(in crate::game) fn granted_flash(&self, object: ObjectId) -> bool {
        self.card_definition(object)
            .is_some_and(|card| !self.pack.has_keyword(card, "Flash"))
            && self.object_has_keyword(object, "Flash")
    }
}

pub(super) fn face_cost(
    engine: &MagicEngine,
    face: FaceDefId,
    id: AbilityDefId,
) -> Option<&ManaCostExpr> {
    if !engine.pack.catalog().face(face)?.abilities.contains(&id) {
        return None;
    }
    engine
        .pack
        .catalog()
        .ability(id)?
        .additional_costs
        .iter()
        .find_map(|c| {
            if let AdditionalCostDefinition::Flash(mana) = c {
                Some(mana)
            } else {
                None
            }
        })
}
pub(super) fn cost(
    engine: &MagicEngine,
    subject: InFlightSubject,
    id: AbilityDefId,
) -> Option<&ManaCostExpr> {
    face_cost(engine, super::replicate::face(engine, subject)?.id, id)
}
pub(super) fn available(engine: &MagicEngine, object: ObjectId, back: bool) -> bool {
    let subject = if back {
        InFlightSubject::CastBack(object)
    } else {
        InFlightSubject::Cast(object)
    };
    super::replicate::face(engine, subject).is_some_and(|face| {
        face.abilities
            .iter()
            .any(|id| cost(engine, subject, *id).is_some())
    })
}
fn elect_required(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &mut Cow<'_, StackChoices>,
) {
    if let Some(face) = super::replicate::face(engine, subject)
        && let Some(id) = face
            .abilities
            .iter()
            .find(|id| cost(engine, subject, **id).is_some())
        && !choices.replicate_payments().contains_key(id)
    {
        choices
            .to_mut()
            .extras_mut()
            .replicate_payments
            .insert(*id, 1);
    }
}

/// Quote the timing route before X is chosen; lock the same election at payment.
/// An independently available instant-timing permission never demands this cost.
#[inline]
pub(super) fn timing_choices<'a>(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &'a StackChoices,
) -> Cow<'a, StackChoices> {
    if !engine.pack.has_paid_flash() {
        return Cow::Borrowed(choices);
    }
    timing_choices_slow(engine, subject, choices)
}

#[cold]
#[inline(never)]
fn timing_choices_slow<'a>(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &'a StackChoices,
) -> Cow<'a, StackChoices> {
    let mut result = Cow::Borrowed(choices);
    let Some(face) = super::replicate::face(engine, subject) else {
        return result;
    };
    let Some(player) = engine.priority_holder() else {
        return result;
    };
    let object = subject.object();
    if !engine.sorcery_timing(player)
        && !engine.flash_permitted(player, object, Some(face.id))
        && !engine.pack.can_cast_face_at_instant_speed(face.id)
        && choices.sneak.is_none()
        && !super::sneak::selected(engine, object)
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && super::madness::cast_source(engine, object, player).is_none()
        && super::miracle::cast_source(engine, object, player).is_none()
        && !super::additional_cost::behold::can_offer_flash(engine, player, object)
    {
        elect_required(engine, subject, &mut result);
    }
    result
}

#[cfg(test)]
#[path = "paid_flash_tests.rs"]
pub(crate) mod tests;
