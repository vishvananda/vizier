use vizier_core::ObjectId;

use super::in_flight::InFlightSubject;

impl InFlightSubject {
    #[must_use]
    pub const fn object_opt(self) -> Option<ObjectId> {
        match self {
            Self::Cast(object)
            | Self::CastBack(object)
            | Self::PlayLand(object)
            | Self::ReturnEntry(object)
            | Self::ResolutionAbility(object)
            | Self::ResolutionSpell(object)
            | Self::TurnUntap(object) => Some(object),
            Self::ActivatedAbility(activation) => Some(activation.source),
            Self::SpecialAction(_)
            | Self::CombatDamage
            | Self::CombatDamageAssignment
            | Self::CombatDeclaration
            | Self::TriggerPlacement(_)
            | Self::TurnBoundary
            | Self::OpeningHand => None,
        }
    }

    /// Returns the subject's object, panicking when it has no object.
    ///
    /// # Panics
    ///
    /// Panics if this subject does not carry an object identity.
    #[must_use]
    pub const fn object(self) -> ObjectId {
        self.object_opt().expect("in-flight subject has no object")
    }
}
