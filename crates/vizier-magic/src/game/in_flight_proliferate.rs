//! Build a mixed-counter choice with its own decision tag and revision fence.
use super::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::MagicState;
use crate::{EngineFault, MagicCommandMeta};
use vizier_core::{ObjectId, PlayerId};

impl InFlightAction {
    pub(crate) fn for_resolution_proliferate(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        player: PlayerId,
        objects: Vec<ObjectId>,
        players: Vec<PlayerId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            player,
            subject,
            InFlightStage::ProliferateChoice { objects, players },
        )
    }
}
