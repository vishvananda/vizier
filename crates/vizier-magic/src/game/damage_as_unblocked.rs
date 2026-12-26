//! CR 510.1c: the permission changes assignment, never the blocked status.
use super::{CombatDamageChoice, CombatDamageTarget, CommandRejection, MagicEngine};
use crate::state::{
    BlockStatus, CombatDamageAssignment, CombatDamageRecipient, CombatState, DamageDivision,
    DefenderRef, ObjectReference,
};
use vizier_content_magic::StaticRestriction;
use vizier_core::{CheckedI64, ObjectId};

impl MagicEngine {
    pub(super) fn as_unblocked_defender(
        &self,
        combat: &CombatState,
        source: ObjectId,
    ) -> Option<DefenderRef> {
        let attacker = combat
            .attackers
            .iter()
            .find(|attacker| attacker.attacker == source)?;
        (matches!(attacker.block_status, BlockStatus::BecameBlocked { .. })).then_some(())?;
        self.may_assign_combat_damage_as_unblocked(source)
            .then(|| attacker.current_defender.clone())
            .flatten()
    }

    /// A rule makes this attacker assign its damage as though no creature
    /// blocked it, so it has no blockers to assign to.
    pub(super) fn assigns_as_unblocked(&self, source: ObjectId) -> bool {
        super::live_rules::binds(
            self,
            source,
            vizier_rules::LiveRule::AssignsDamageAsUnblocked,
        )
    }

    pub(super) fn may_assign_combat_damage_as_unblocked(&self, source: ObjectId) -> bool {
        self.static_restrictions(source)
            .is_some_and(|restrictions| {
                restrictions.contains(&StaticRestriction::MayAssignCombatDamageAsUnblocked)
            })
    }

    /// A full defender assignment uses the permission. A partial assignment is
    /// left to ordinary validation (and therefore needs trample's lethal rule).
    pub(super) fn chosen_as_unblocked_damage(
        &self,
        combat: &CombatState,
        source: ObjectId,
        choices: &[&CombatDamageChoice],
    ) -> Option<Result<Vec<CombatDamageAssignment>, CommandRejection>> {
        let defender = self.as_unblocked_defender(combat, source)?;
        let target = match defender {
            DefenderRef::Player(player) => CombatDamageTarget::Player(player),
            DefenderRef::Planeswalker(ObjectReference::Live(object))
            | DefenderRef::Battle(ObjectReference::Live(object)) => {
                CombatDamageTarget::Object(object)
            }
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
            | DefenderRef::Battle(ObjectReference::LastKnown(_)) => return None,
        };
        let mut selected = None;
        let mut seen = Vec::new();
        for choice in choices {
            if seen.contains(&choice.recipient) {
                return Some(Err(CommandRejection::DuplicateCombatDamageRecipient));
            }
            seen.push(choice.recipient);
            if choice.recipient == target {
                selected = Some(*choice);
            } else if choice.amount != 0
                || !combat.blockers.iter().any(|blocker| {
                    blocker.attackers.contains(&source)
                        && choice.recipient == CombatDamageTarget::Object(blocker.blocker)
                })
            {
                return None;
            }
        }
        let choice = selected?;
        let power = self.combat_damage_assignment_amount(source).ok()?.get();
        // With no remaining blockers declining deals no damage (CR 510.1c).
        let no_blockers = !combat
            .blockers
            .iter()
            .any(|blocker| blocker.attackers.contains(&source));
        if choice.amount == 0 && no_blockers && !self.object_has_keyword(source, "Trample") {
            return Some(Ok(vec![CombatDamageAssignment {
                source,
                recipients: vec![DamageDivision {
                    recipient: CombatDamageRecipient::Defender(defender),
                    amount: CheckedI64::ZERO,
                }],
            }]));
        }
        if choice.amount != power {
            return Some(Err(CommandRejection::CombatDamageTotal));
        }
        Some(Ok(vec![CombatDamageAssignment {
            source,
            recipients: vec![DamageDivision {
                recipient: CombatDamageRecipient::Defender(defender),
                amount: CheckedI64::new(power),
            }],
        }]))
    }
}
