use std::collections::BTreeMap;

use vizier_core::{ActorId, ClientCommandId};

use super::{
    BoundaryWork, CommittedBatch, MagicCommand, MagicCommandMeta, MagicOutcome, MagicState,
    PriorityGrantCause, in_flight,
};

#[doc(hidden)]
pub type StoredOutcome =
    vizier_engine::command::StoredOutcome<MagicCommandMeta, MagicCommand, MagicOutcome>;
#[doc(hidden)]
pub type StoredResume = vizier_engine::command::StoredResume<MagicCommandMeta, MagicCommand>;

/// Complete engine payload exposed only for trusted serialization adapters.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicEngineRecord {
    pub initial_state: MagicState,
    /// A trusted replay baseline after journal compaction, if any.
    pub journal_base_state: Option<MagicState>,
    pub state: MagicState,
    pub idempotency: BTreeMap<(ActorId, ClientCommandId), StoredOutcome>,
    pub batches: Vec<CommittedBatch>,
    pub had_committed_batch: bool,
    pub last_priority_grant_cause: PriorityGrantCause,
    pub in_flight: Option<in_flight::InFlightAction>,
    pub boundary_work: Option<BoundaryWork>,
    pub work_budget: u32,
}
