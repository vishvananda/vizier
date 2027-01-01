//! Recipient pending-state admission shared by the player view and root.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::SemanticReferenceGraph;
use crate::{MagicEngine, SimulationError};
use vizier_core::PlayerId;

/// Public seat binding, without a private stage, subject object or command ID.
/// Retaining a continuation does not authorize its recipient to answer it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDecisionControl {
    pub subject: PlayerId,
    pub authority: PlayerId,
}

pub(super) fn export_control(
    engine: &MagicEngine,
) -> Result<Option<SemanticDecisionControl>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    if cursor.address != engine.rules_query().address() {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(Some(SemanticDecisionControl {
        subject: cursor.decision_player,
        authority: engine
            .decision_authority(cursor.decision_player)
            .ok_or(SimulationError::InvalidObservation)?,
    }))
}

impl SemanticReferenceGraph {
    /// A bare pending marker can describe an opponent's private wait, but it
    /// cannot stand in for a continuation offered to this recipient.
    pub(crate) fn pending_continuation_count(&self) -> u8 {
        self.continuation_subjects()
            .into_iter()
            .flatten()
            .fold(0, |count, _| count + 1)
    }

    fn continuation_subjects(&self) -> [Option<PlayerId>; 31] {
        macro_rules! subjects {
            ($($field:ident),+ $(,)?) => {
                [$(self.$field.as_ref().map(|pending| pending.decision_player)),+]
            };
        }
        subjects!(
            pending_modes,
            pending_entry_values,
            pending_payment,
            pending_variables,
            pending_targets,
            pending_object_choice,
            pending_object_group,
            pending_clash,
            pending_public_library_piles,
            pending_voting,
            pending_text_word,
            pending_tap_state,
            pending_mana_ability_choice,
            pending_trigger_order,
            pending_optional_untap,
            pending_constrained_untap,
            pending_turn_replacement,
            pending_opening_bottom,
            pending_coin_flip,
            pending_component_choice,
            pending_damage_order,
            pending_draw_replacement,
            pending_life_gain_replacement,
            pending_death_replacement,
            pending_destruction_protection,
            pending_cleanup_discard,
            pending_legend_rule,
            pending_value_choice,
            pending_proliferate,
            pending_venture,
            pending_discard_placement,
        )
    }

    /// Structural admission also applies to a nonexecutable private wait.
    pub(crate) fn validate_decision_control(&self) -> Result<(), SimulationError> {
        self.validate_retained_source_candidates()?;
        self.validate_effect_copy_entry()?;
        self.validate_entry_selection()?;
        self.validate_bidding()?;
        if let Some(payoff) = &self.voting_payoff {
            let matching = match payoff.stage {
                crate::VotingPayoffStage::Selection => self.pending_object_group.is_some(),
                crate::VotingPayoffStage::Discard => {
                    self.pending_object_choice.as_ref().is_some_and(|c| {
                        c.origin == crate::SemanticObjectChoiceOrigin::EvaluatedDiscard
                    })
                }
            };
            if !matching || self.pending_voting.is_some() {
                return Err(SimulationError::InvalidObservation);
            }
        }
        if self.bounded_draw_progress.is_some()
            && (self.resolving.is_none()
                || (self.pending_variables.is_none()
                    && self.pending_draw_replacement.is_none()
                    && self.pending_component_choice.is_none()
                    && self.pending_object_group.as_ref().is_none_or(|choice| {
                        !matches!(
                            choice.kind,
                            crate::ObjectGroupChoiceKind::MiracleReveal
                                | crate::ObjectGroupChoiceKind::LibrarySelection
                        )
                    })))
        {
            return Err(SimulationError::InvalidObservation);
        }
        let continuations = self.pending_continuation_count();
        if continuations > 1 || (!self.pending && continuations != 0) {
            return Err(SimulationError::InvalidObservation);
        }
        let Some(control) = self.decision_control else {
            return if continuations == 0 {
                Ok(())
            } else {
                Err(SimulationError::InvalidObservation)
            };
        };
        if !self.pending
            || [control.subject, control.authority]
                .into_iter()
                .any(|id| !self.players.iter().any(|player| player.id == id))
            || self
                .continuation_subjects()
                .into_iter()
                .flatten()
                .any(|subject| subject != control.subject)
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    /// Public bids retain a continuation for both sides. Only its decision
    /// authority receives an actionable variable in the client view.
    pub(crate) fn validate_bidding(&self) -> Result<(), SimulationError> {
        use crate::state::BidPosition;
        use crate::{SemanticObjectReference, SemanticPendingSubject, SemanticParticipation, SemanticResolvingReference};
        use SimulationError::InvalidObservation as Invalid;
        let Some(bid) = &self.bidding else {
            return Ok(());
        };
        let pending = self.pending_variables.as_ref().ok_or(Invalid)?;
        let SemanticPendingSubject::ResolutionAbility(handle) = pending.subject else {
            return Err(Invalid);
        };
        let resolver = SemanticResolvingReference::Object(SemanticObjectReference::Present(handle));
        let controller = self.stack.iter().find(|row| row.object == handle)
            .and_then(|row| row.spell.as_ref())
            .and_then(|row| row.characteristics.controller);
        if self.resolving != Some(resolver)
            || controller != Some(bid.controller)
            || self.bounded_draw_progress.is_some()
            || self.resolution_progress.is_some()
            || !self.resolving_illegal_slots.is_empty()
            || pending.effect_entry
            || pending.mana_ability.is_some()
            || !pending.entry_values.is_empty()
            || !pending.entry_integers.is_empty()
            || !pending.prior.is_empty()
        {
            return Err(Invalid);
        }
        let position = bid.position(&self.topology.player_ring, |player| {
            self.players.iter().any(|row| row.id == player && match row.participation {
                SemanticParticipation::Playing => true,
                SemanticParticipation::Lost { .. } | SemanticParticipation::Left { .. }
                | SemanticParticipation::Conceded { .. } => false,
            })
        });
        let Some(BidPosition::Ask { player, minimum }) = position else {
            return Err(Invalid);
        };
        if pending.decision_player != player
            || pending.variables.as_slice() != [crate::game::resolution_evaluation::bidding::variable(minimum)]
        {
            return Err(Invalid);
        }
        Ok(())
    }

    /// Check departed source-choice aliases against their permitted snapshots.
    /// # Errors
    /// Rejects foreign candidates, nondeparted snapshots and duplicate aliases.
    pub fn validate_retained_source_candidates(&self) -> Result<(), SimulationError> {
        let Some(choice) = &self.pending_object_choice else {
            return Ok(());
        };
        if !choice.retained_candidates.is_empty()
            && (choice.origin != crate::SemanticObjectChoiceOrigin::EvaluatedSource
                || choice.retained_candidates.iter().any(|(handle, snapshot)| {
                    handle.0 == 0
                        || !choice.candidates.contains(handle)
                        || !self.snapshots.iter().any(|row| {
                            row.handle == *snapshot
                                && matches!(
                                    row.incarnation,
                                    crate::SemanticIncarnation::Departed(_)
                                )
                        })
                }))
        {
            return Err(SimulationError::InvalidObservation);
        }
        let snapshots = choice
            .retained_candidates
            .values()
            .collect::<std::collections::BTreeSet<_>>();
        if snapshots.len() != choice.retained_candidates.len() {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    pub(crate) fn validate_reconstructed_control(
        &self,
        engine: &MagicEngine,
    ) -> Result<(), SimulationError> {
        if export_control(engine)? != self.decision_control {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    /// An executable root needs exactly one typed continuation while paused.
    pub(crate) fn validate_pending_continuation(&self) -> Result<(), SimulationError> {
        self.validate_decision_control()?;
        let continuations = self.pending_continuation_count();
        if self.pending && continuations == 0 {
            return Err(SimulationError::IncompleteKnowledge);
        }
        Ok(())
    }
}
