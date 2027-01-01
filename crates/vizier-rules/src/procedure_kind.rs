//! Shared operand domains for the existing tagged procedure actions.
//!
//! Keep these tags stable: they are integer operands in persisted programs.
//! The action envelope's continuation slot remains unchanged even for a mode
//! that never asks a player to choose.

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HideawayProcedureKind {
        Inspect = 1,
        ReturnToHand = 2,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RandomHandProcedureKind {
        RevealAndDiscardRandomCreature = 1,
        RevealRandomCardForConditionalLife = 2,
        RevealRandomCardAndExchangeOwnership = 3,
    }
}

impl RandomHandProcedureKind {
    #[must_use]
    pub fn from_operand(value: i64) -> Option<Self> {
        u8::try_from(value).ok().and_then(Self::from_tag)
    }

    #[must_use]
    pub const fn requires_player_choice(self) -> bool {
        matches!(self, Self::RevealRandomCardForConditionalLife)
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LinkedExileProcedureKind {
        RetainTarget = 1,
        RetainTargetAndAurasUntilSourceLeavesOrUntaps = 2,
        SacrificeSourceAndReturn = 3,
        UntilSourceLeaves = 4,
        ExileAndReturnTransformed = 5,
        ImprintTarget = 6,
        WhileSourceRemains = 7,
        ReturnChampion = 8,
        ExileLinkedTarget = 9,
        ReturnAtNextEndStep = 10,
        ReturnDelayedGroup = 11,
        ExileAndReturnTransformedUnderOwner = 12,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LinkedExileSetFollowup {
        /// A successful exile ends the duration of earlier sets of this source.
        ReturnPrevious = 1,
        /// Each actual return under the ability controller creates a trigger.
        ObserveControlledEntry = 2,
    }
}

impl LinkedExileSetFollowup {
    #[must_use]
    pub fn from_operand(value: i64) -> Option<Self> {
        u8::try_from(value).ok().and_then(Self::from_tag)
    }
}

impl LinkedExileProcedureKind {
    #[must_use]
    pub fn from_operand(value: i64) -> Option<Self> {
        u8::try_from(value).ok().and_then(Self::from_tag)
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ObjectSetZoneChangeMode {
        Discard = 1,
        ExileAndDraw = 2,
        BattlefieldArrivalsWithControlLoss = 3,
        /// Exile the selected objects; return the actual exile arrivals at the next end step.
        ExileAndReturnAtNextEndStep = 4,
        /// Put the objects on top of their owners' libraries as one move
        /// (rule 401.4). Each owner's objects are listed from the top down.
        OnTopOfOwnersLibraries = 5,
        /// As `OnTopOfOwnersLibraries`, on the bottom. Each owner's objects
        /// are listed from the bottom up.
        AtBottomOfOwnersLibraries = 6,
        /// As `AtBottomOfOwnersLibraries`, in a random order (rule 401.4).
        AtRandomBottomOfOwnersLibraries = 7,
        /// Each selected card in a hand is discarded and each selected
        /// permanent is sacrificed, all as one event (rule 101.4).
        SacrificeAndDiscard = 27,
        /// One move to both ends of the owners' libraries. The first set is
        /// listed from the top down, the additional set from the bottom up.
        AtBothEndsOfOwnersLibraries = 28,
        /// One simultaneous move, with each owner's cards listed from
        /// the top of their graveyard down (rule 404.3).
        IntoOwnersGraveyards = 29,
    }
}

impl ObjectSetZoneChangeMode {
    #[must_use]
    pub fn from_operand(value: i64) -> Option<Self> {
        u8::try_from(value).ok().and_then(Self::from_tag)
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ResourceSequenceMode {
        FractionalLoss = 1,
        OptionalDiscardThenDamage = 2,
        CoordinatedTapAndLandDestruction = 3,
        EachPlayerMayPutPermanentFromHand = 4,
        OptionalTopCardAnte = 5,
    }
}

/// A resource mode with its own operand, rather than an ambiguous pair.
/// Authoring retains its existing u16 counts; evaluation decodes the IR's i64
/// operands without narrowing them to the source language's range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceSequenceKind<Count = u16> {
    FractionalLoss { divisor: Count },
    OptionalDiscardThenDamage { maximum: Count },
    CoordinatedTapAndLandDestruction,
    EachPlayerMayPutPermanentFromHand,
    OptionalTopCardAnte { life_total: Count },
}

impl<Count: Copy> ResourceSequenceKind<Count> {
    #[must_use]
    pub const fn mode(self) -> ResourceSequenceMode {
        match self {
            Self::FractionalLoss { .. } => ResourceSequenceMode::FractionalLoss,
            Self::OptionalDiscardThenDamage { .. } => {
                ResourceSequenceMode::OptionalDiscardThenDamage
            }
            Self::CoordinatedTapAndLandDestruction => {
                ResourceSequenceMode::CoordinatedTapAndLandDestruction
            }
            Self::EachPlayerMayPutPermanentFromHand => {
                ResourceSequenceMode::EachPlayerMayPutPermanentFromHand
            }
            Self::OptionalTopCardAnte { .. } => ResourceSequenceMode::OptionalTopCardAnte,
        }
    }
}

impl<Count: Copy + Into<i64>> ResourceSequenceKind<Count> {
    #[must_use]
    pub fn operands(self) -> (i64, i64) {
        let parameter = match self {
            Self::FractionalLoss { divisor } => divisor.into(),
            Self::OptionalDiscardThenDamage { maximum } => maximum.into(),
            Self::OptionalTopCardAnte { life_total } => life_total.into(),
            Self::CoordinatedTapAndLandDestruction | Self::EachPlayerMayPutPermanentFromHand => 0,
        };
        (i64::from(self.mode().tag()), parameter)
    }
}

impl ResourceSequenceKind<i64> {
    #[must_use]
    pub fn from_operands(mode: i64, parameter: i64) -> Option<Self> {
        let mode = ResourceSequenceMode::from_tag(u8::try_from(mode).ok()?)?;
        match mode {
            ResourceSequenceMode::FractionalLoss if parameter > 0 => {
                Some(Self::FractionalLoss { divisor: parameter })
            }
            ResourceSequenceMode::OptionalDiscardThenDamage if parameter >= 0 => {
                Some(Self::OptionalDiscardThenDamage { maximum: parameter })
            }
            ResourceSequenceMode::CoordinatedTapAndLandDestruction if parameter == 0 => {
                Some(Self::CoordinatedTapAndLandDestruction)
            }
            ResourceSequenceMode::EachPlayerMayPutPermanentFromHand if parameter == 0 => {
                Some(Self::EachPlayerMayPutPermanentFromHand)
            }
            ResourceSequenceMode::OptionalTopCardAnte if parameter >= 0 => {
                Some(Self::OptionalTopCardAnte {
                    life_total: parameter,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "procedure_kind_tests.rs"]
mod tests;

#[cfg(test)]
mod ordered_graveyard_tests {
    use super::ObjectSetZoneChangeMode;

    #[test]
    fn graveyard_order_mode_refuses_unknown_and_truncated_operands() {
        let mode = ObjectSetZoneChangeMode::IntoOwnersGraveyards;
        assert_eq!(mode.tag(), 29);
        assert_eq!(ObjectSetZoneChangeMode::from_operand(29), Some(mode));
        for value in [-1, 0, 255, 285] {
            assert_eq!(ObjectSetZoneChangeMode::from_operand(value), None);
        }
    }
}

#[cfg(test)]
mod selected_exile_mode_tests {
    use super::ObjectSetZoneChangeMode;
    #[test]
    fn exile_return_mode_roundtrips_and_unknown_operands_fail_closed() {
        let mode = ObjectSetZoneChangeMode::ExileAndReturnAtNextEndStep;
        assert_eq!(mode.tag(), 4);
        assert_eq!(ObjectSetZoneChangeMode::from_operand(4), Some(mode));
        for value in [-1, 0, 8, 256] {
            assert_eq!(ObjectSetZoneChangeMode::from_operand(value), None);
        }
    }
}

#[cfg(test)]
mod linked_set_tests {
    use super::LinkedExileSetFollowup as Followup;

    #[test]
    fn linked_set_followups_refuse_unassigned_operands() {
        assert_eq!(Followup::from_operand(1), Some(Followup::ReturnPrevious));
        assert_eq!(
            Followup::from_operand(2),
            Some(Followup::ObserveControlledEntry)
        );
        for value in [-1, 0, 3, 255, 257] {
            assert_eq!(Followup::from_operand(value), None);
        }
    }
}
