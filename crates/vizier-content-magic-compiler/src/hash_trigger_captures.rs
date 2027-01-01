//! Stable trigger capture tags and their typed cost operands in evidence.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, capture: crate::TriggerCapture) {
    use crate::{ReplicateCost, SquadCost, TriggerCapture};
    hash.tag(capture.tag());
    match capture {
        TriggerCapture::ReplicatePayments(ReplicateCost::Mana(cost))
        | TriggerCapture::SquadPayments(SquadCost::Mana(cost)) => hash.u32(cost.index()),
        TriggerCapture::ReplicatePayments(
            ReplicateCost::Energy(count) | ReplicateCost::Casualty(count),
        )
        | TriggerCapture::SquadPayments(SquadCost::ExileGraveyard(count)) => {
            hash.u32(u32::from(count));
        }
        TriggerCapture::PriorQualifiedCasts(casts) => hash.u32(u32::from(casts.qualifier.tag())),
        TriggerCapture::ReplicatePayments(ReplicateCost::SpellMana)
        | TriggerCapture::PaidCounterAmount
        | TriggerCapture::TimesKicked
        | TriggerCapture::ExploitedBySource
        | TriggerCapture::EnlistedCreature
        | TriggerCapture::ActivatedObject
        | TriggerCapture::ActivatedStackAbility
        | TriggerCapture::ZoneChangeSuccessor
        | TriggerCapture::SourceZoneChangeSuccessor
        | TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
        | TriggerCapture::DamagedBySourceThisTurnDied
        | TriggerCapture::LifeLost
        | TriggerCapture::LifeGained
        | TriggerCapture::DefendingPlayer
        | TriggerCapture::GiftRecipient
        | TriggerCapture::PriorSpellsCastThisTurn
        | TriggerCapture::SpellManaSpent
        | TriggerCapture::SpellColorsSpent
        | TriggerCapture::SpellColoredManaSpent
        | TriggerCapture::ConspirePaid
        | TriggerCapture::SourceCastFromHand
        | TriggerCapture::ZoneChangePredecessor
        | TriggerCapture::AttackingPlayer
        | TriggerCapture::DamageRecipientObject
        | TriggerCapture::StepAttachedObject
        | TriggerCapture::BattlefieldEntryActor
        | TriggerCapture::DrawingPlayer
        | TriggerCapture::BattlefieldEntryController
        | TriggerCapture::DiscardCauseController
        | TriggerCapture::DiscardingPlayer
        | TriggerCapture::EventMembers
        | TriggerCapture::BlockPairMembers
        | TriggerCapture::SpellCaster => {}
    }
}
