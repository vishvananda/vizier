//! Capture the declared defender before combat or the source can disappear.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{CombatState, TypedValue};
use vizier_content_magic::TriggerCapture;
use vizier_core::ObjectId;

pub(in crate::game) fn capture(
    combat: &CombatState,
    source: ObjectId,
    captures: &[TriggerCapture],
) -> Result<Vec<TypedValue>, super::EngineFault> {
    captures
        .iter()
        .map(|capture| match capture {
            TriggerCapture::DefendingPlayer => combat
                .attackers
                .iter()
                .find(|attacker| attacker.attacker == source)
                .map(|attacker| TypedValue::Player(attacker.defending_player))
                .ok_or(super::EngineFault::TriggerPlayer),
            TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
            | TriggerCapture::DamagedBySourceThisTurnDied
            | TriggerCapture::LifeLost
            | TriggerCapture::LifeGained
            | TriggerCapture::EnlistedCreature
            | TriggerCapture::ActivatedStackAbility
            | TriggerCapture::ActivatedObject
            | TriggerCapture::SourceZoneChangeSuccessor
            | TriggerCapture::ZoneChangeSuccessor
            | TriggerCapture::ZoneChangePredecessor
            | TriggerCapture::GiftRecipient
            | TriggerCapture::ExploitedBySource
            | TriggerCapture::ConspirePaid
            | TriggerCapture::ReplicatePayments(_)
            | TriggerCapture::SquadPayments(_)
            | TriggerCapture::TimesKicked
            | TriggerCapture::PaidCounterAmount
            | TriggerCapture::SourceCastFromHand
            | TriggerCapture::SpellManaSpent
            | TriggerCapture::SpellColorsSpent
            | TriggerCapture::SpellColoredManaSpent
            | TriggerCapture::PriorSpellsCastThisTurn
            | TriggerCapture::PriorQualifiedCasts(_)
            | TriggerCapture::DamageRecipientObject
            | TriggerCapture::StepAttachedObject
            | TriggerCapture::BattlefieldEntryActor
            | TriggerCapture::DrawingPlayer
            | TriggerCapture::BattlefieldEntryController
            | TriggerCapture::DiscardCauseController
            | TriggerCapture::DiscardingPlayer
            | TriggerCapture::SpellCaster
            | TriggerCapture::AttackingPlayer
            | TriggerCapture::EventMembers
            | TriggerCapture::BlockPairMembers => {
                Err(super::EngineFault::TriggerConditionProgramUnhandled)
            }
        })
        .collect()
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::state::CombatId;
    use crate::state::{AttackOrigin, AttackerAssignment, BlockStatus, CombatStage, DefenderRef};
    use std::collections::BTreeSet;
    use vizier_core::{EventSeq, PlayerId};

    pub(in crate::game) fn blocked_attacker_captures_its_own_defender_in_multiplayer() {
        let a = PlayerId(1);
        let b = PlayerId(2);
        let c = PlayerId(3);
        let subject = ObjectId::from_parts(11, 1);
        let other = ObjectId::from_parts(12, 1);
        let combat = CombatState {
            id: CombatId(1),
            phase_owner: a,
            attacking_players: vec![a],
            defending_players: vec![b, c],
            player_attacks: BTreeSet::new(),
            declared_defenders: std::collections::BTreeSet::new(),
            had_attackers: true,
            stage: CombatStage::BlockersDeclared,
            attackers: [(other, b), (subject, c)]
                .into_iter()
                .map(|(attacker, defender)| AttackerAssignment {
                    attacker,
                    controller: a,
                    origin: AttackOrigin::Declared,
                    declared_defender: DefenderRef::Player(defender),
                    current_defender: Some(DefenderRef::Player(defender)),
                    defending_player: defender,
                    declared_at: EventSeq(1),
                    block_status: BlockStatus::BecameBlocked { event: EventSeq(2) },
                    band: None,
                    blockers_seen: BTreeSet::new(),
                })
                .collect(),
            blockers: Vec::new(),
            damage_step: None,
        };
        let captures = [TriggerCapture::DefendingPlayer];
        assert_eq!(
            capture(&combat, subject, &captures).unwrap(),
            [TypedValue::Player(c)]
        );
        assert_eq!(
            capture(&combat, other, &captures).unwrap(),
            [TypedValue::Player(b)]
        );
        assert!(capture(&combat, ObjectId::from_parts(99, 1), &captures).is_err());
        assert!(capture(&combat, subject, &[TriggerCapture::LifeLost]).is_err());
        assert!(capture(&combat, subject, &[]).unwrap().is_empty());
        // A planeswalker's controller is the defender even when it, or the
        // attacker, no longer has a current combat destination.
        let mut redirected = combat;
        redirected.attackers[1].declared_defender = DefenderRef::Planeswalker(
            crate::state::ObjectReference::Live(ObjectId::from_parts(20, 1)),
        );
        redirected.attackers[1].current_defender = None;
        assert_eq!(
            capture(&redirected, subject, &captures).unwrap(),
            [TypedValue::Player(c)]
        );
    }
}
