//! The fence a suspended command checks before it resumes: the state it was
//! suspended in must be the state it resumes in.

use super::{InFlightAction, InFlightStage, decision_id};
use crate::game::EngineFault;
use crate::state::MagicState;

impl InFlightAction {
    /// Checks the fence against the engine's current state. In search mode
    /// the canonical state hash is skipped: the revision, event sequence,
    /// transaction, event chain and RNG checks remain.
    pub(crate) fn validate_fence_in(&self, engine: &crate::MagicEngine) -> Result<(), EngineFault> {
        self.validate_fence_hashed(
            &engine.state,
            engine.execution_mode != crate::ExecutionMode::Search,
        )
    }

    fn validate_fence_hashed(&self, state: &MagicState, hashed: bool) -> Result<(), EngineFault> {
        if self.meta.match_id != state.header.match_id
            || self.address != state.active_flow_address()
            || state.flow_context(self.address).is_err()
            || self.meta.base_revision != state.revision
            || self.base_event != state.next_event
            || self.base_transaction != state.next_transaction
            || self.base_event_chain_hash != state.event_chain_hash
            || (hashed && self.base_state_hash != state.canonical_hash())
            || self.rng_checkpoint != state.rng
        {
            return Err(EngineFault::InFlightFenceMismatch);
        }
        if self.decision != decision_id(self.base_transaction, self.stage.tag())?
            || self.decision_revision <= self.meta.base_revision
            || (matches!(
                self.stage,
                InFlightStage::Modes { .. }
                    | InFlightStage::EntryValues(_)
                    | InFlightStage::Variables { .. }
                    | InFlightStage::Targets { .. }
                    | InFlightStage::ObjectChoice { .. }
                    | InFlightStage::PlayerChoice { .. }
                    | InFlightStage::TapStateChoice { .. }
                    | InFlightStage::TextWordChoice { .. }
                    | InFlightStage::DamageOrder { .. }
                    | InFlightStage::ReplacementChoice { .. }
                    | InFlightStage::ObjectGroupChoice { .. }
                    | InFlightStage::ComponentChoice { .. }
                    | InFlightStage::DiscardPlacementChoice { .. }
            ) && (!self.activated_mana_abilities.is_empty()
                || !self.activated_special_mana.is_empty()
                || !self.spent_floating.is_empty()))
            || (matches!(self.stage, InFlightStage::ManaAbilityChoice { .. })
                && !self.activated_special_mana.is_empty())
            || self.mana_ability.as_ref().is_some_and(|mana_ability| {
                if mana_ability.payment_resume.is_some() {
                    mana_ability.next_mana_trigger.is_none()
                        || !matches!(self.stage, InFlightStage::Modes { .. })
                        || !matches!(
                            self.subject,
                            super::InFlightSubject::ResolutionAbility(_)
                                | super::InFlightSubject::ResolutionSpell(_)
                        )
                } else {
                    self.subject
                        != super::InFlightSubject::ActivatedAbility(
                            crate::game::AbilityActivation {
                                source: mana_ability.activation.source,
                                ability_ordinal: mana_ability.activation.ability_ordinal,
                            },
                        )
                        || (mana_ability.next_mana_trigger.is_some()
                            && !matches!(self.stage, InFlightStage::Modes { .. }))
                }
            })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.validate_replacement_history_stage()?;
        if hashed && self.resume_hash != self.calculate_hash() {
            return Err(EngineFault::InFlightResumeHashMismatch);
        }
        Ok(())
    }
}
