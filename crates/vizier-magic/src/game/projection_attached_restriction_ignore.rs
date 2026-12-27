#![forbid(clippy::wildcard_enum_match_arm)]
//! Static special actions use the same issued object/ordinal handles as morph.
use super::{MagicEngine, OfferBuilder, PlayerId, ViewerProjection, VisibleActionKind};

#[cold]
#[inline(never)]
pub(super) fn object_choice(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
) -> Option<super::VisibleObjectChoiceDecision> {
    use crate::game::in_flight::{InFlightStage, InFlightSubject};
    let cursor = engine.in_flight.as_ref()?;
    let action = match cursor.subject {
        InFlightSubject::ActivatedAbility(action) => action,
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return None,
    };
    let (_, sacrifice) = crate::game::attached_restriction_ignore::ability(engine, action)?;
    let InFlightStage::ObjectChoice { candidates, .. } = &cursor.stage else {
        return None;
    };
    let authority = engine.decision_authority(cursor.decision_player)?;
    if authority != viewer || cursor.address != engine.rules_query().address() {
        return None;
    }
    let mut candidates = candidates
        .iter()
        .map(|object| projection.handle(*object))
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    Some(super::VisibleObjectChoiceDecision {
        id: cursor.decision,
        revision: cursor.decision_revision,
        subject: cursor.decision_player,
        authority,
        cancelable: engine.object_choice_can_cancel(),
        prompt: if sacrifice {
            "Choose a permanent you control to sacrifice"
        } else {
            "Choose a card from your graveyard to exile"
        }
        .to_owned(),
        candidates,
        chosen: Vec::new(),
    })
}

#[cold]
#[inline(never)]
pub(super) fn project(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    for action in crate::game::attached_restriction_ignore::actions(engine, viewer) {
        builder.push(
            VisibleActionKind::ActivateAbility,
            Some(projection.handle(action.source)),
            "Pay to ignore this Aura's restrictions until end of turn",
        );
        builder
            .offers
            .last_mut()
            .expect("inserted offer")
            .ability_ordinal = Some(action.ability_ordinal);
    }
}
