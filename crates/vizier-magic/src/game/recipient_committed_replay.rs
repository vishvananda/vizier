//! Bounded native replay shared by recipient evidence source adapters.
//! This accepts trusted production batches, not external transcripts. Scratch
//! state shares immutable sections and retains no journal or pending command.

use std::collections::BTreeMap;

use super::{HistorySourceError, MagicEngine};
use crate::recipient::history::MAX_HISTORY_RECORDS;
use crate::state::{CauseRef, CommittedBatch, CommittedEvent, CommittedResult, EventTransaction};

pub(in crate::game) struct CommittedReplay<'batch> {
    engine: MagicEngine,
    batch: &'batch CommittedBatch,
    next: usize,
}

impl<'batch> CommittedReplay<'batch> {
    pub(in crate::game) fn new(
        base: &MagicEngine,
        batch: &'batch CommittedBatch,
    ) -> Result<Self, HistorySourceError> {
        check_batch(base, batch)?;
        Ok(Self {
            engine: capture_engine(base),
            batch,
            next: 0,
        })
    }

    pub(in crate::game) const fn engine(&self) -> &MagicEngine {
        &self.engine
    }

    pub(in crate::game) fn advance(
        &mut self,
        event: &CommittedEvent,
    ) -> Result<(), HistorySourceError> {
        if self.batch.events.get(self.next) != Some(event) {
            return Err(HistorySourceError::Position);
        }
        let game = self.engine.state.active_game_id();
        // Search-only disposable mode skips native chain hashing; source
        // evidence needs the production chain and drops only each inverse.
        let mut transaction = EventTransaction::new_production(&mut self.engine.state, 4);
        transaction
            .stage(event)
            .map_err(|_| HistorySourceError::Engine)?;
        transaction.persist_slice();
        if self.engine.state.active_game_id() != game {
            return Err(HistorySourceError::UnsupportedFlow);
        }
        self.next += 1;
        Ok(())
    }

    pub(in crate::game) fn finish(mut self) -> Result<MagicEngine, HistorySourceError> {
        if self.next != self.batch.events.len() {
            return Err(HistorySourceError::Position);
        }
        EventTransaction::new_production(&mut self.engine.state, 1)
            .commit()
            .map_err(|_| HistorySourceError::Engine)?;
        if self.engine.state.revision != self.batch.revision
            || self.engine.state.event_chain_hash != self.batch.event_chain_hash
            || self.engine.state.canonical_hash() != self.batch.state_hash
        {
            return Err(HistorySourceError::Position);
        }
        self.engine.had_committed_batch = true;
        Ok(self.engine)
    }
}

fn check_batch(base: &MagicEngine, batch: &CommittedBatch) -> Result<(), HistorySourceError> {
    if batch.events.len() > MAX_HISTORY_RECORDS {
        return Err(HistorySourceError::Bound);
    }
    if batch.base_revision != base.state.revision
        || batch.base_revision.0.checked_add(1) != Some(batch.revision.0)
        || batch.actor.0 == 0
        || batch.result != CommittedResult::Applied
        || batch.events.first().map(|event| event.sequence) != Some(batch.first_event)
        || batch.events.first().map(|event| event.provenance.cause)
            != Some(CauseRef::Command(batch.command))
        || batch
            .events
            .iter()
            .any(|event| event.provenance.transaction != base.state.next_transaction)
    {
        return Err(HistorySourceError::Position);
    }
    Ok(())
}

pub(in crate::game) fn capture_engine(base: &MagicEngine) -> MagicEngine {
    MagicEngine {
        pack: base.pack.clone(),
        characteristic_rules: base.characteristic_rules.clone(),
        initial_state: base.initial_state.clone(),
        journal_base_state: None,
        state: base.state.clone(),
        idempotency: BTreeMap::new(),
        batches: Vec::new(),
        committed_hash: None,
        had_committed_batch: base.had_committed_batch,
        last_priority_grant_cause: base.last_priority_grant_cause,
        in_flight: None,
        boundary_work: None,
        work_budget: base.work_budget,
        execution_mode: super::ExecutionMode::Production,
        rules_text_cache: base.rules_text_cache.clone(),
        assumed_unbounded_mana: BTreeMap::new(),
        cost_query_regions: None,
        count_order: Vec::new(),
        resolution_progress: None,
    }
}
