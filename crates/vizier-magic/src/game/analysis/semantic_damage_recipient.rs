//! The public player and the permanent alternatives in a recipient decision.
//! The chooser alone receives an action. Rebuilds never sample chance again.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::state::DecisionValue;
use crate::{
    CardPack, ObjectGroupChoiceKind, SemanticObjectReference, SemanticParticipation,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference,
    SemanticTriggerCapture,
};
use vizier_content_magic::public_object_selection::RECIPIENT_PLAYER;
use vizier_core::PlayerId;
use vizier_rules::{DecisionKind, Operation};

impl SemanticReferenceGraph {
    /// The empty answer stands for the player already named by the event or
    /// the recorded draw. The choice cannot name a third player or a target.
    #[must_use]
    pub fn damage_recipient_player(&self) -> Option<PlayerId> {
        let choice = self.pending_object_group.as_ref()?;
        let SemanticPendingSubject::ResolutionAbility(source) = choice.subject else {
            return None;
        };
        if choice.kind != ObjectGroupChoiceKind::PlayerOrPlaneswalker
            || self.resolving
                != Some(SemanticResolvingReference::Object(
                    SemanticObjectReference::Present(source),
                ))
            || choice.source != Some(source)
            || choice.minimum != 0
            || choice.maximum != 1
            || choice.ordered
            || choice.candidates.is_empty()
            || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
            || choice.mode_position.is_some()
            || choice.mandatory_payment
            || choice.optional_sacrifice_or_damage
            || choice.resource_payment.is_some()
            || choice.combat_declaration.is_some()
            || !choice.completed_sacrifice_slots.is_empty()
            || !choice.prior.is_empty()
            || !choice.prior_placements.is_empty()
            || !choice.inspected.is_empty()
        {
            return None;
        }
        let trigger = self
            .stack
            .iter()
            .find(|entry| entry.object == source)?
            .references
            .triggered
            .as_ref()?;
        if trigger.controller != choice.decision_player
            || self.decision_control?.subject != choice.decision_player
        {
            return None;
        }
        let player = if let [SemanticTriggerCapture::Player(active)] = trigger.captures.as_slice() {
            if self.resolution_progress.as_ref().is_some_and(|record| {
                record.visit.is_some()
                    || record.wait != 0
                    || !record.answers.is_empty()
                    || !record.selections.is_empty()
                    || !record.values.is_empty()
            }) {
                return None;
            }
            *active
        } else {
            let progress = self.resolution_progress.as_ref()?;
            let [DecisionValue::Player(drawn)] = progress.answers.as_slice() else {
                return None;
            };
            // Recipient graphs currently describe free-for-all seats.
            if *drawn == trigger.controller
                || progress.wait != 1
                || progress.visit.is_some()
                || !progress.selections.is_empty()
                || !progress.values.is_empty()
            {
                return None;
            }
            *drawn
        };
        self.players
            .iter()
            .any(|state| {
                state.id == player && state.participation == SemanticParticipation::Playing
            })
            .then_some(player)
    }

    /// Recheck the whole candidate set using the pinned definition and
    /// effective characteristics. Ownership and target restrictions do not
    /// constrain these alternatives (CR 115.10a).
    pub(crate) fn valid_damage_recipient(&self, pack: &CardPack) -> bool {
        let Some(player) = self.damage_recipient_player() else {
            return false;
        };
        let Some(group) = &self.pending_object_group else {
            return false;
        };
        let Some(trigger) = self
            .stack
            .iter()
            .find(|entry| Some(entry.object) == group.source)
            .and_then(|entry| entry.references.triggered.as_ref())
        else {
            return false;
        };
        if trigger.cardpack_hash != pack.canonical_hash() {
            return false;
        }
        let Some(program) = pack
            .catalog()
            .ability(trigger.definition)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|id| pack.catalog().program(id))
        else {
            return false;
        };
        let random = program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Choose {
                    kind: DecisionKind::PlayerAtRandom,
                    ..
                }
            )
        });
        if !program.captures.contains(&RECIPIENT_PLAYER)
            || random
                == matches!(
                    trigger.captures.as_slice(),
                    [SemanticTriggerCapture::Player(_)]
                )
        {
            return false;
        }
        let Some(walker) = pack.planeswalker_type() else {
            return false;
        };
        let mut count = 0;
        for row in &self.battlefield {
            if row.characteristics.controller == Some(player)
                && row.characteristics.type_line.card_types.contains(&walker)
                && row
                    .permanent
                    .as_ref()
                    .is_some_and(|permanent| !permanent.phased_out)
            {
                if group.candidates.binary_search(&row.handle).is_err() {
                    return false;
                }
                count += 1;
            }
        }
        count == group.candidates.len()
    }
}
