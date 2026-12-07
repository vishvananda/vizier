//! Engine-owned records for a resumable command boundary.
use super::{EngineFault, MagicCommandMeta};
use crate::state::{BoundaryStage, CommittedEvent, MagicState, ObjectReference, TypedValue};
use vizier_content_magic::AbilityDefId;
use vizier_core::{CheckedI64, EventSeq, PlayerId};

/// Complete engine-owned state for one resumable command boundary.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryWork {
    /// Executing transaction metadata; a recorded answer retains its original receipt owner.
    pub meta: MagicCommandMeta,
    pub working_state: MagicState,
    pub events: Vec<CommittedEvent>,
    pub observed_triggers: Vec<BoundaryObservedTrigger>,
    /// Last journal event scanned for deferred boundary trigger observations.
    pub observed_through: Option<EventSeq>,
    pub frame: BoundaryGameFrame,
    pub parent: Option<EventSeq>,
    pub stage: BoundaryStage,
    pub completed_iterations: u64,
    pub completed_slices: u64,
    pub work_budget: u32,
    pub evaluation: Option<crate::state::EvaluationWork>,
}

/// Game-relative values for the current step of a match-wide transaction.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryGameFrame {
    pub address: crate::state::FlowAddress,
    pub turn_start: Option<BoundaryTurnStart>,
    pub priority_holder: Option<PlayerId>,
}

impl BoundaryGameFrame {
    pub(super) fn validate_for(&self, state: &MagicState) -> Result<(), EngineFault> {
        if self.address != state.active_flow_address() {
            return Err(EngineFault::InFlightFenceMismatch);
        }
        let context = state
            .flow_context(self.address)
            .map_err(|_| EngineFault::InFlightFenceMismatch)?;
        let players = &context.instance().players;
        if self
            .turn_start
            .is_some_and(|turn| !players.contains_key(&turn.player))
            || self
                .priority_holder
                .is_some_and(|player| !players.contains_key(&player))
        {
            return Err(EngineFault::InFlightFenceMismatch);
        }
        Ok(())
    }
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryObservedTrigger {
    pub address: crate::state::FlowAddress,
    pub ability: AbilityDefId,
    pub program: vizier_content_magic::ProgramId,
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub caused_by: EventSeq,
    pub captured: Vec<TypedValue>,
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryTurnStart {
    pub player: PlayerId,
    pub untapped_lands: CheckedI64,
}
