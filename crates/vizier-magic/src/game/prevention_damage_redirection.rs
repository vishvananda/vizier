//! Redirect a named source's damage from a player to a permanent.

use super::{DamageAffected, EngineFault, RulesQuery};
use crate::state::{
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE, DamageEvent, DamageRecipient, EffectKind,
    EffectState, MagicEventKind, ObjectReference, RulesSource,
    TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE, TypedValue,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

struct PlayerDamageRedirection {
    player: PlayerId,
    source: ObjectId,
    destination: ObjectId,
    single_use: bool,
}

impl PlayerDamageRedirection {
    fn from_effect(query: &RulesQuery<'_>, effect: &EffectState) -> Option<Self> {
        let EffectKind::Replacement(replacement) = &effect.kind else {
            return None;
        };
        let ((
            Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE),
            [
                TypedValue::Player(player),
                TypedValue::Object(source),
                TypedValue::Object(ObjectReference::Live(destination)),
            ],
            _,
        )
        | (
            Some(TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE),
            [TypedValue::Player(player), TypedValue::Object(source)],
            RulesSource::Object(ObjectReference::Live(destination)),
        )) = (
            replacement.predicate,
            effect.captured.as_slice(),
            &effect.source,
        )
        else {
            return None;
        };
        if !query.player_is_playing(*player)
            || !super::attached_redirection::can_receive_redirected_damage(query, *destination)
        {
            return None;
        }
        Some(Self {
            player: *player,
            source: source_incarnation(query, source)?,
            destination: *destination,
            single_use: replacement.remaining.is_some(),
        })
    }

    fn matches_recipient(&self, recipient: &DamageRecipient) -> bool {
        matches!(recipient, DamageRecipient::Player { player, amount, .. }
            if *player == self.player && *amount > CheckedI64::ZERO)
    }
}

fn source_incarnation(query: &RulesQuery<'_>, source: &ObjectReference) -> Option<ObjectId> {
    match source {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(known) => Some(query.last_known(*known)?.object.id),
    }
}

pub(super) fn affected(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
) -> Option<DamageAffected> {
    let redirection = PlayerDamageRedirection::from_effect(query, effect)?;
    damage
        .assignments
        .iter()
        .any(|assignment| {
            source_incarnation(query, &assignment.source) == Some(redirection.source)
                && assignment
                    .recipients
                    .iter()
                    .any(|recipient| redirection.matches_recipient(recipient))
        })
        .then_some(DamageAffected::Player(redirection.player))
}

pub(super) fn apply(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    before: EffectState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let redirection = PlayerDamageRedirection::from_effect(query, &before)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut redirected = false;
    for assignment in &mut damage.assignments {
        if source_incarnation(query, &assignment.source) != Some(redirection.source) {
            continue;
        }
        for recipient in &mut assignment.recipients {
            if redirection.matches_recipient(recipient) {
                *recipient = DamageRecipient::Object {
                    object: redirection.destination,
                    amount: super::recipient_amount(recipient),
                };
                redirected = true;
            }
        }
    }
    if !redirected {
        return Err(EngineFault::ProgramEvaluation);
    }
    if redirection.single_use {
        mutations.push(MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before),
        });
    }
    Ok(())
}

impl RulesQuery<'_> {
    /// The controller of `source` and each other permanent that they
    /// control. One pass over the battlefield.
    pub(super) fn controller_and_other_permanents(
        &self,
        source: ObjectId,
    ) -> Result<(std::collections::BTreeSet<ObjectId>, Option<PlayerId>), EngineFault> {
        let controller = self
            .controller(source)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let mut others = std::collections::BTreeSet::new();
        for object in
            self.rules_objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
        {
            if object != source && self.controller(object) == Some(controller) {
                others.insert(object);
            }
        }
        Ok((others, Some(controller)))
    }
}
