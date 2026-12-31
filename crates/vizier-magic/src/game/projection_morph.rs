use super::{
    MagicEngine, ObjectId, OfferBuilder, PlayerId, ViewerProjection, VisibleActionKind, ZoneKind,
};
use crate::game::morph::{ability, cast_allowed};

#[cold]
#[inline(never)]
pub(super) fn project_hand_action(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    let Some(ability) = ability(engine, object) else {
        return;
    };
    let subject =
        crate::game::in_flight::InFlightSubject::ActivatedAbility(crate::game::AbilityActivation {
            source: object,
            ability_ordinal: ability.ordinal,
        });
    if !cast_allowed(engine, viewer, object)
        || !engine.subject_can_pay(viewer, subject, &crate::state::StackChoices::default())
    {
        return;
    }
    builder.push(
        VisibleActionKind::ActivateAbility,
        Some(projection.handle(object)),
        "Cast face down",
    );
    let offer = builder.offers.last_mut().expect("inserted offer");
    offer.ability_ordinal = Some(ability.ordinal);
    offer.ability_definition = Some(ability.id);
}

/// Rule 116.2j: the offer to turn a face-down conspiracy face up.
#[cold]
#[inline(never)]
pub(super) fn project_agenda_actions(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    for &object in engine.objects_in(engine.location(ZoneKind::Command, None)) {
        if !crate::game::hidden_agenda::owns_hidden(engine, viewer, object) {
            continue;
        }
        builder.push(
            VisibleActionKind::ActivateAbility,
            Some(projection.handle(object)),
            "Turn face up",
        );
        if let Some(offer) = builder.offers.last_mut() {
            offer.ability_ordinal = Some(0);
        }
    }
}

#[cold]
#[inline(never)]
pub(super) fn project_turn_up_actions(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    for &object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        if !engine
            .state
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .is_some_and(|card| card.face.face_down.is_some())
        {
            continue;
        }
        if engine.controller(object) != Some(viewer) {
            continue;
        }
        if crate::game::manifest::face_up_payment(engine, viewer, object).is_some() {
            builder.push(
                VisibleActionKind::ActivateAbility,
                Some(projection.handle(object)),
                "Turn face up",
            );
            builder
                .offers
                .last_mut()
                .expect("inserted offer")
                .ability_ordinal = Some(if ability(engine, object).is_some() {
                u32::MAX
            } else {
                0
            });
        }
        if !crate::game::face_down_cast::is_face_down(engine, object)
            || crate::game::object_change::prohibited(
                engine.rules_query(),
                object,
                vizier_rules::ObjectChange::TurnFaceUp,
            )
        {
            continue;
        }
        let Some(ability) = ability(engine, object) else {
            continue;
        };
        let activation = crate::game::AbilityActivation {
            source: object,
            ability_ordinal: ability.ordinal,
        };
        if engine
            .effective_activated_ability_definition(object, ability.ordinal)
            .is_none()
        {
            continue;
        }
        let subject = crate::game::in_flight::InFlightSubject::ActivatedAbility(activation);
        let can_pay = if engine.subject_has_variable_cost(subject) {
            engine
                .payable_variable_range(viewer, subject)
                .is_ok_and(|range| range.is_some())
        } else {
            engine.subject_can_pay(viewer, subject, &crate::state::StackChoices::default())
        };
        if !can_pay {
            continue;
        }
        builder.push(
            VisibleActionKind::ActivateAbility,
            Some(projection.handle(object)),
            "Turn face up",
        );
        let offer = builder.offers.last_mut().expect("inserted offer");
        offer.ability_ordinal = Some(ability.ordinal);
        offer.ability_definition = Some(ability.id);
    }
}
