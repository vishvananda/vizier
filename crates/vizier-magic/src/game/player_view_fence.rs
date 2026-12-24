//! Cheap trusted-host admission fence. It is not a recipient fact or wire ID.

use vizier_core::{ClientCommandId, DecisionId, EventSeq, Hash256, MatchId, StateRevision};

use crate::MagicEngine;
use crate::game::PriorityGrantCause;
use crate::state::BoundaryStage;

/// An engine position, including changes to a choice that commit no events.
/// Its private fields must remain at the host; never send it to a recipient.
#[derive(Clone, PartialEq, Eq)]
pub struct PlayerViewFence {
    match_id: MatchId,
    content: Hash256,
    state_epoch: u64,
    revision: StateRevision,
    next_event: EventSeq,
    retained_batches: usize,
    had_committed_batch: bool,
    priority_cause: PriorityGrantCause,
    decision: Option<(ClientCommandId, DecisionId, StateRevision, Hash256)>,
    boundary: Option<BoundaryFence>,
}

#[derive(Clone, PartialEq, Eq)]
struct BoundaryFence {
    command: ClientCommandId,
    stage: BoundaryStage,
    iterations: u64,
    slices: u64,
    working_epoch: u64,
    next_event: EventSeq,
    events: usize,
}

impl MagicEngine {
    /// Capture the position that owns an issued player view. The mutation
    /// epoch distinguishes divergent states at matching command counters.
    /// The existing resume hash accounts for changes to a held decision.
    /// Compare a retained fence before binding any response to that view.
    #[must_use]
    pub fn player_view_fence(&self) -> PlayerViewFence {
        PlayerViewFence {
            match_id: self.match_id(),
            content: self.card_pack().canonical_hash(),
            state_epoch: self.state.memo_epoch_value(),
            revision: self.state.revision,
            next_event: self.state.next_event,
            retained_batches: self.batches.len(),
            had_committed_batch: self.had_committed_batch,
            priority_cause: self.last_priority_grant_cause,
            decision: self.in_flight.as_ref().map(|cursor| {
                (
                    cursor.meta.command_id,
                    cursor.decision,
                    cursor.decision_revision,
                    cursor.resolved_resume_hash(),
                )
            }),
            boundary: self.boundary_work.as_ref().map(|work| BoundaryFence {
                command: work.meta.command_id,
                stage: work.stage,
                iterations: work.completed_iterations,
                slices: work.completed_slices,
                working_epoch: work.working_state.memo_epoch_value(),
                next_event: work.working_state.next_event,
                events: work.events.len(),
            }),
        }
    }
}
