//! The fence a suspended command checks before it resumes: the state it was
//! suspended in must be the state it resumes in.

use vizier_core::Hash256;

use super::{InFlightAction, InFlightStage, decision_id};
use crate::game::EngineFault;
use crate::state::MagicState;

impl InFlightAction {
    /// Checks the fence against the engine's current state. In search mode
    /// the canonical state hash is skipped: the revision, event sequence,
    /// transaction, event chain and RNG checks remain.
    pub(crate) fn validate_fence_in(&self, engine: &crate::MagicEngine) -> Result<(), EngineFault> {
        let expected_hash = match engine.execution_mode {
            crate::ExecutionMode::Search => None,
            crate::ExecutionMode::Production | crate::ExecutionMode::Checked => Some(
                engine
                    .cached_state_hash()
                    .unwrap_or_else(|| engine.state.canonical_hash()),
            ),
        };
        self.validate_fence_with_hash(&engine.state, expected_hash)
    }

    fn validate_fence_with_hash(
        &self,
        state: &MagicState,
        expected_hash: Option<Hash256>,
    ) -> Result<(), EngineFault> {
        if self.meta.match_id != state.header.match_id
            || self.address != state.active_flow_address()
            || state.flow_context(self.address).is_err()
            || self.meta.base_revision != state.revision
            || self.base_event != state.next_event
            || self.base_transaction != state.next_transaction
            || self.base_event_chain_hash != state.event_chain_hash
            || expected_hash.is_some_and(|hash| self.base_state_hash != hash)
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
        if expected_hash.is_some() && self.resume_hash != self.calculate_hash() {
            return Err(EngineFault::InFlightResumeHashMismatch);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};

    use super::super::{InFlightAction, InFlightStage, InFlightSubject, UnhashedFences};
    use crate::ExecutionMode;
    use crate::game::test_support::{FOREST, engine_with_decks};
    use crate::game::{CommandOrigin, EngineFault, MagicCommandMeta};
    use crate::state::StackChoices;

    #[test]
    fn search_defers_resume_hash_and_mode_switch_materializes_it() {
        let mut engine = engine_with_decks(MatchId([167; 16]), &[FOREST; 40], &[FOREST; 40]);
        engine.set_execution_mode(ExecutionMode::Search);
        let player = PlayerId(1);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(99),
            actor: ActorId(101),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let mut cursor = {
            let _fences = UnhashedFences::enter();
            InFlightAction::new(
                engine.state(),
                meta,
                player,
                InFlightSubject::TurnBoundary,
                InFlightStage::Payment(StackChoices::default()),
            )
            .expect("in-flight payment")
        };
        assert_eq!(cursor.base_state_hash, Hash256::ZERO);
        assert_eq!(cursor.resume_hash, Hash256::ZERO);
        assert_eq!(cursor.resolved_resume_hash(), cursor.calculate_hash());
        assert_ne!(cursor.resolved_resume_hash(), Hash256::ZERO);
        assert!(cursor.validate_fence_in(&engine).is_ok());

        // Production rejects an unmaterialized zero resume hash.
        let mut production_engine = engine.clone();
        production_engine.execution_mode = ExecutionMode::Production;
        assert_eq!(
            cursor.validate_fence_in(&production_engine),
            Err(EngineFault::InFlightFenceMismatch)
        );
        cursor.base_state_hash = production_engine.state().canonical_hash();
        assert_eq!(
            cursor.validate_fence_in(&production_engine),
            Err(EngineFault::InFlightResumeHashMismatch)
        );

        // Switching out of Search through set_execution_mode materializes both hashes.
        cursor.base_state_hash = Hash256::ZERO;
        cursor.resume_hash = Hash256::ZERO;
        engine.in_flight = Some(cursor);
        engine.set_execution_mode(ExecutionMode::Production);
        let materialized = engine.in_flight.as_ref().expect("in_flight retained");
        assert_eq!(
            materialized.base_state_hash,
            engine.state().canonical_hash()
        );
        assert_eq!(materialized.resume_hash, materialized.calculate_hash());
        assert!(materialized.validate_fence_in(&engine).is_ok());
    }
}
