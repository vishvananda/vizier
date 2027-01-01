//! Capture hashes retain the mana encoding and distinguish energy operands.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{ReplicateCost, SquadCost, TriggerCapture};
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, capture: TriggerCapture) {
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
        | TriggerCapture::TimesKicked
        | TriggerCapture::ExploitedBySource
        | TriggerCapture::EnlistedCreature
        | TriggerCapture::ActivatedObject
        | TriggerCapture::ZoneChangeSuccessor
        | TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
        | TriggerCapture::DamagedBySourceThisTurnDied
        | TriggerCapture::LifeLost
        | TriggerCapture::LifeGained
        | TriggerCapture::DefendingPlayer
        | TriggerCapture::GiftRecipient
        | TriggerCapture::PriorSpellsCastThisTurn
        | TriggerCapture::ActivatedStackAbility
        | TriggerCapture::PaidCounterAmount
        | TriggerCapture::SpellManaSpent
        | TriggerCapture::SpellColorsSpent
        | TriggerCapture::SpellColoredManaSpent
        | TriggerCapture::ConspirePaid
        | TriggerCapture::SourceCastFromHand
        | TriggerCapture::SourceZoneChangeSuccessor
        | TriggerCapture::ZoneChangePredecessor
        | TriggerCapture::DamageRecipientObject
        | TriggerCapture::StepAttachedObject
        | TriggerCapture::BattlefieldEntryActor
        | TriggerCapture::DrawingPlayer
        | TriggerCapture::BattlefieldEntryController
        | TriggerCapture::DiscardCauseController
        | TriggerCapture::DiscardingPlayer
        | TriggerCapture::EventMembers
        | TriggerCapture::BlockPairMembers
        | TriggerCapture::SpellCaster
        | TriggerCapture::AttackingPlayer => {}
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn replicate_hash_preserves_mana_and_commits_energy_quantity() {
        let hash_capture = |capture| {
            let mut hasher = CanonicalHasher::new(b"capture-test");
            hash(&mut hasher, capture);
            hasher.finish()
        };
        let mut legacy = CanonicalHasher::new(b"capture-test");
        legacy.tag(11);
        legacy.u32(7);
        assert_eq!(
            hash_capture(TriggerCapture::ReplicatePayments(ReplicateCost::Mana(
                crate::CostExprId::from_index(7)
            ))),
            legacy.finish()
        );
        assert_ne!(
            hash_capture(TriggerCapture::ReplicatePayments(ReplicateCost::Energy(3))),
            hash_capture(TriggerCapture::ReplicatePayments(ReplicateCost::Energy(5)))
        );
        assert_ne!(
            hash_capture(TriggerCapture::ReplicatePayments(ReplicateCost::Energy(3))),
            hash_capture(TriggerCapture::ReplicatePayments(ReplicateCost::Mana(
                crate::CostExprId::from_index(3)
            )))
        );
    }
}
