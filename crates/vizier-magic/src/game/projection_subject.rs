//! Recipient object-choice subjects.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::InFlightSubject;
use crate::state::EffectId;

pub(super) fn special_action(subject: InFlightSubject) -> Option<EffectId> {
    match subject {
        InFlightSubject::SpecialAction(effect) => Some(effect),
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => None,
    }
}
