//! "All combat damage that would be dealt to you by unblocked creatures is
//! dealt to this creature instead" (rules 510.2, 614.9 and 616.1). The rule
//! of a permanent and the effect of a resolution redirect the damage event,
//! so the damaged player chooses between them and other replacements. Work:
//! one visit of each assignment of the event for each such rule; combat
//! damage without one asks nothing.

use vizier_content_magic::StaticDamageSource;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::EngineFault;
use super::RulesQuery;
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, EffectKind, EffectState, ObjectReference,
    ObjectRole, RulesSource,
};

fn is_dealt_to(recipient: &DamageRecipient, damaged: PlayerId) -> bool {
    matches!(recipient, DamageRecipient::Player { player, amount, .. }
        if *player == damaged && *amount > CheckedI64::ZERO)
}

impl RulesQuery<'_> {
    /// The player and the creature of the rule of an untapped permanent.
    pub(super) fn standing_unblocked_redirection(
        &self,
        source: ObjectId,
    ) -> Option<(PlayerId, ObjectId)> {
        let untapped = self.object(source).is_some_and(
            |row| matches!(&row.role, ObjectRole::Permanent(permanent) if !permanent.tapped),
        );
        (untapped && super::attached_redirection::can_receive_redirected_damage(self, source))
            .then(|| self.controller(source))
            .flatten()
            .map(|player| (player, source))
    }

    /// The player and the creature of the effect of a resolution. A creature
    /// that left the battlefield takes no damage.
    pub(super) fn created_unblocked_redirection(
        &self,
        effect: &EffectState,
    ) -> Option<(PlayerId, ObjectId)> {
        let EffectKind::Replacement(replacement) = &effect.kind else {
            return None;
        };
        let (
            Some(crate::state::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE),
            RulesSource::Object(ObjectReference::Live(destination)),
            [crate::state::TypedValue::Player(player)],
        ) = (
            replacement.predicate,
            &effect.source,
            effect.captured.as_slice(),
        )
        else {
            return None;
        };
        (self.player_is_playing(*player)
            && super::attached_redirection::can_receive_redirected_damage(self, *destination))
        .then_some((*player, *destination))
    }

    fn is_unblocked_combat_damage(
        &self,
        assignment: &DamageSourceAssignment,
        destination: ObjectId,
    ) -> Result<bool, EngineFault> {
        Ok(assignment.combat
            && self.static_damage_source_matches(
                &assignment.source,
                &StaticDamageSource::UnblockedCreature,
                destination,
            )?)
    }

    /// Whether the event has damage that the redirection to `destination`
    /// changes.
    pub(super) fn unblocked_redirection_applies(
        &self,
        damage: &DamageEvent,
        (player, destination): (PlayerId, ObjectId),
    ) -> Result<bool, EngineFault> {
        for assignment in &damage.assignments {
            if assignment
                .recipients
                .iter()
                .any(|recipient| is_dealt_to(recipient, player))
                && self.is_unblocked_combat_damage(assignment, destination)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Each part of the event is redirected at once: it is one event.
    pub(super) fn redirect_unblocked_damage(
        &self,
        damage: &mut DamageEvent,
        (player, destination): (PlayerId, ObjectId),
    ) -> Result<(), EngineFault> {
        for assignment in &mut damage.assignments {
            if !self.is_unblocked_combat_damage(assignment, destination)? {
                continue;
            }
            for recipient in &mut assignment.recipients {
                if let DamageRecipient::Player {
                    player: damaged,
                    amount,
                    ..
                } = *recipient
                    && damaged == player
                {
                    *recipient = DamageRecipient::Object {
                        object: destination,
                        amount,
                    };
                }
            }
        }
        Ok(())
    }
}
