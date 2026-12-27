//! In-process benchmark experiment, deliberately absent from host/wire APIs.
use super::{
    BoundaryWork, ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaLoopAssumption, PriorityGrantCause, StoredOutcome, in_flight::InFlightAction,
};
use crate::state::{
    CommittedBatch,
    journal_experiment::{self as experiment, Rewind},
};
use std::{collections::BTreeMap, sync::Arc};
use vizier_core::{ActorId, ClientCommandId, PlayerId};

/// Consumed once, immediately after the corresponding experimental submit.
/// Valid only on that engine with no intervening changes.
pub struct ExperimentalRewind {
    state: Rewind,
    metadata: Metadata,
}

impl ExperimentalRewind {
    /// Restore the parent, including pending decisions and engine metadata.
    pub fn apply(mut self, engine: &mut MagicEngine) {
        self.state.apply(&mut engine.state);
        self.metadata.exchange(engine);
    }
}

/// One already explored edge. Redo uses committed events through the existing
/// reducer; this is not Cantrip's lower-level memory-write redo.
pub struct ExperimentalEdge {
    batches: Vec<CommittedBatch>,
    metadata: Metadata,
    undo: Option<Rewind>,
}

impl ExperimentalEdge {
    /// Visit the parent; no other engine mutation may intervene.
    ///
    /// # Panics
    /// Panics if this edge is already at its parent.
    pub fn undo(&mut self, engine: &mut MagicEngine) {
        self.undo
            .take()
            .expect("edge is at child")
            .apply(&mut engine.state);
        self.metadata.exchange(engine);
    }

    /// Revisit the child without executing card programs or command validation.
    ///
    /// # Panics
    /// Panics unless the matching engine is at this edge's parent.
    pub fn redo(&mut self, engine: &mut MagicEngine) {
        assert!(self.undo.is_none(), "edge is at parent");
        self.undo = Some(experiment::replay(&mut engine.state, &self.batches));
        self.metadata.exchange(engine);
    }
}

impl MagicEngine {
    /// Match the ordinary hypothesis runner's event/deduplication retention.
    ///
    /// # Panics
    /// Panics outside search execution mode.
    pub fn experimental_trim_search_history(&mut self) {
        assert_eq!(self.execution_mode, ExecutionMode::Search);
        self.discard_search_history();
    }

    /// Execute a production command with retained rollback records. Only
    /// independently owned search engines are accepted. No recipient admission.
    ///
    /// # Panics
    /// Panics outside search mode or inside another journal capture.
    pub fn experimental_reversible_submit(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> (MagicOutcome, ExperimentalRewind) {
        assert_eq!(self.execution_mode, ExecutionMode::Search);
        let metadata = Metadata::capture(self);
        let address = experiment::address(&self.state);
        let (outcome, state) = experiment::capture(address, || self.submit(meta, command));
        self.experimental_trim_search_history();
        (outcome, ExperimentalRewind { state, metadata })
    }

    /// Record an edge for the cached-visit experiment. The caller verifies full
    /// state and continuation equivalence before timing this benchmark API.
    ///
    /// # Panics
    /// Panics outside search mode, with untrimmed history, or inside another capture.
    pub fn experimental_record_edge(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> (MagicOutcome, ExperimentalEdge) {
        assert_eq!(self.execution_mode, ExecutionMode::Search);
        assert!(self.batches.is_empty(), "start with trimmed search history");
        let metadata = Metadata::capture(self);
        let address = experiment::address(&self.state);
        let (outcome, undo) = experiment::capture(address, || self.submit(meta, command));
        let batches = self.batches.clone();
        self.experimental_trim_search_history();
        (
            outcome,
            ExperimentalEdge {
                batches,
                metadata,
                undo: Some(undo),
            },
        )
    }
}

struct Metadata {
    idempotency: BTreeMap<(ActorId, ClientCommandId), StoredOutcome>,
    batches: Vec<CommittedBatch>,
    had_committed_batch: bool,
    last_priority_grant_cause: PriorityGrantCause,
    in_flight: Option<InFlightAction>,
    boundary_work: Option<Box<BoundaryWork>>,
    work_budget: u32,
    assumed_unbounded_mana: BTreeMap<PlayerId, ManaLoopAssumption>,
    resolution_progress: Option<Box<super::resolution_evaluation::ResolutionRecord>>,
    cost_query_regions: Option<Arc<super::cost_query_regions::CostQueryRegions>>,
    count_order: Vec<vizier_core::ObjectId>,
}

impl Metadata {
    fn capture(engine: &MagicEngine) -> Self {
        // Exhaustive: a new engine field requires an explicit experiment decision.
        let MagicEngine {
            pack: _,
            characteristic_rules: _,
            initial_state: _,
            journal_base_state: _,
            state: _,
            rules_text_cache: _,
            committed_hash: _,
            execution_mode: _,
            idempotency,
            batches,
            had_committed_batch,
            last_priority_grant_cause,
            in_flight,
            boundary_work,
            work_budget,
            assumed_unbounded_mana,
            resolution_progress,
            cost_query_regions,
            count_order,
        } = engine;
        Self {
            idempotency: idempotency.clone(),
            batches: batches.clone(),
            had_committed_batch: *had_committed_batch,
            last_priority_grant_cause: *last_priority_grant_cause,
            in_flight: in_flight.clone(),
            boundary_work: boundary_work.clone(),
            work_budget: *work_budget,
            assumed_unbounded_mana: assumed_unbounded_mana.clone(),
            resolution_progress: resolution_progress.clone(),
            cost_query_regions: cost_query_regions.clone(),
            count_order: count_order.clone(),
        }
    }

    fn exchange(&mut self, engine: &mut MagicEngine) {
        std::mem::swap(&mut self.idempotency, &mut engine.idempotency);
        std::mem::swap(&mut self.batches, &mut engine.batches);
        std::mem::swap(
            &mut self.had_committed_batch,
            &mut engine.had_committed_batch,
        );
        std::mem::swap(
            &mut self.last_priority_grant_cause,
            &mut engine.last_priority_grant_cause,
        );
        std::mem::swap(&mut self.in_flight, &mut engine.in_flight);
        std::mem::swap(&mut self.boundary_work, &mut engine.boundary_work);
        std::mem::swap(&mut self.work_budget, &mut engine.work_budget);
        std::mem::swap(
            &mut self.assumed_unbounded_mana,
            &mut engine.assumed_unbounded_mana,
        );
        std::mem::swap(
            &mut self.resolution_progress,
            &mut engine.resolution_progress,
        );
        std::mem::swap(&mut self.cost_query_regions, &mut engine.cost_query_regions);
        std::mem::swap(&mut self.count_order, &mut engine.count_order);
    }
}
