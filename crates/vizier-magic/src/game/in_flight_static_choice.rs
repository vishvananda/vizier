//! Static special actions reuse the object/ordinal action identity, as morph does.
use super::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{AbilityActivation, EngineFault, MagicCommandMeta};
use crate::state::MagicState;
use vizier_core::ObjectId;

impl InFlightAction {
    pub(crate) fn for_static_ability_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        candidates: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            InFlightSubject::ActivatedAbility(activation),
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        )
    }

    pub(crate) fn continue_static_ability_choice(
        &mut self,
        activation: AbilityActivation,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::ActivatedAbility(activation)
            || !matches!(self.stage, InFlightStage::ObjectChoice { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}
