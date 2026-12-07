use vizier_core::ObjectId;

use super::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta};
use crate::state::MagicState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalUntapProgress {
    pub constrained_choices: Vec<ObjectId>,
    pub remaining: Vec<ObjectId>,
    pub kept_tapped: Vec<ObjectId>,
}

impl InFlightAction {
    pub(crate) fn for_optional_untap_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        target: ObjectId,
        progress: OptionalUntapProgress,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::TurnUntap(target),
            InFlightStage::TapStateChoice {
                target,
                optional_untap: Some(progress),
            },
        )
    }

    pub(crate) fn continue_optional_untap_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        target: ObjectId,
        progress: OptionalUntapProgress,
    ) -> Result<(), EngineFault> {
        if !matches!(
            self.subject,
            InFlightSubject::TurnUntap(_) | InFlightSubject::TurnBoundary
        ) || !matches!(
            self.stage,
            InFlightStage::ObjectChoice { .. }
                | InFlightStage::ReplacementChoice { .. }
                | InFlightStage::ObjectGroupChoice { .. }
                | InFlightStage::DiscardPlacementChoice { .. }
                | InFlightStage::TapStateChoice {
                    optional_untap: Some(_),
                    ..
                }
        ) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.subject = InFlightSubject::TurnUntap(target);
        self.stage = InFlightStage::TapStateChoice {
            target,
            optional_untap: Some(progress),
        };
        self.decision = super::decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}
