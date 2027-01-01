#![forbid(clippy::wildcard_enum_match_arm)]
//! Stable tags for zone provenance and explicit trigger captures.
use super::{PriorCasts, TriggerCapture, ZoneChangeReasonFilter};

impl ZoneChangeReasonFilter {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Sacrifice => 2,
            Self::NotSacrifice => 3,
            Self::Discard => 4,
            Self::DiesOrExiled => 5,
            Self::ExploitedBySource => 6,
            Self::Cycling => 7,
            Self::Mill => 8,
            Self::MillByEachPlayer => 9,
            Self::WhileControllerActivatesCraft => 10,
        }
    }
}

impl TriggerCapture {
    /// Whether the value is a number that the payment of the observed spell
    /// gives.
    #[must_use]
    pub const fn is_spell_payment(self) -> bool {
        matches!(
            self,
            Self::SpellManaSpent | Self::SpellColorsSpent | Self::SpellColoredManaSpent
        )
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::ActivePlayerUntappedLandsAtTurnStart => 1,
            Self::DamagedBySourceThisTurnDied => 2,
            Self::LifeLost => 3,
            Self::PaidCounterAmount => 19,
            Self::DefendingPlayer => 4,
            Self::EnlistedCreature => 16,
            Self::ActivatedObject => 5,
            Self::ActivatedStackAbility => 21,
            Self::ZoneChangeSuccessor => 6,
            Self::SourceZoneChangeSuccessor => 22,
            Self::ZoneChangePredecessor => 13,
            Self::PriorSpellsCastThisTurn => 7,
            Self::PriorQualifiedCasts(PriorCasts { by_you: false, .. }) => 35,
            Self::PriorQualifiedCasts(PriorCasts { by_you: true, .. }) => 36,
            Self::SpellManaSpent => 18,
            Self::SpellColorsSpent => 114,
            Self::SpellColoredManaSpent => 115,
            Self::GiftRecipient => 8,
            Self::ExploitedBySource => 9,
            Self::TimesKicked => 10,
            Self::ConspirePaid => 17,
            Self::ReplicatePayments(crate::ReplicateCost::Mana(_)) => 11,
            Self::ReplicatePayments(crate::ReplicateCost::Energy(_)) => 20,
            Self::ReplicatePayments(crate::ReplicateCost::SpellMana) => 94,
            Self::ReplicatePayments(crate::ReplicateCost::Casualty(_)) => 135,
            Self::SourceCastFromHand => 12,
            Self::SquadPayments(crate::SquadCost::Mana(_)) => 14,
            Self::SquadPayments(crate::SquadCost::ExileGraveyard(_)) => 15,
            Self::AttackingPlayer => 23,
            Self::DamageRecipientObject => 24,
            Self::StepAttachedObject => 25,
            Self::BattlefieldEntryActor => 26,
            Self::SpellCaster => 27,
            Self::DrawingPlayer => 28,
            Self::BattlefieldEntryController => 29,
            Self::LifeGained => 30,
            Self::DiscardingPlayer => 31,
            Self::EventMembers => 33,
            Self::BlockPairMembers => 34,
            Self::DiscardCauseController => 37,
        }
    }
}
