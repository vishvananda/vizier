//! Reuse section hashes only along one committed history and setup root.
use std::sync::{Arc, Mutex};

use vizier_core::{Hash256, StateRevision};

use super::{ExecutionMode, MagicEngine};
use crate::state::{CommittedEvent, IncrementalStateHash, MagicState};

#[derive(Clone)]
pub(super) struct CommittedStateHash {
    revision: StateRevision,
    epoch: u64,
    initial_state: Arc<Mutex<MagicState>>,
    pub(super) hash: Arc<IncrementalStateHash>,
}

impl MagicEngine {
    /// Called before staging a new boundary. Trusted setup and test helpers can
    /// edit state without accepting a batch; those edits cannot inherit hashes.
    pub(super) fn invalidate_changed_commit_hash(&mut self) {
        let stale = self.committed_hash.as_ref().is_some_and(|cached| {
            cached.revision != self.state.revision()
                || cached.epoch != self.state.memo_epoch_value()
                || !Arc::ptr_eq(&cached.initial_state, &self.initial_state)
                // Checked execution also admits internal fixtures that write
                // topology fields directly, outside the mutation accessors.
                || (self.execution_mode == ExecutionMode::Checked
                    && cached.hash.root() != self.state.canonical_hash())
        });
        if stale || self.execution_mode == ExecutionMode::Search {
            self.committed_hash = None;
        }
    }

    /// Returns the cached canonical state hash when the incremental hash matches
    /// the current state's revision, memo epoch, and initial setup root.
    pub(super) fn cached_state_hash(&self) -> Option<Hash256> {
        if self.execution_mode == ExecutionMode::Search {
            return None;
        }
        let cached = self.committed_hash.as_ref()?;
        if cached.revision != self.state.revision()
            || cached.epoch != self.state.memo_epoch_value()
            || !Arc::ptr_eq(&cached.initial_state, &self.initial_state)
        {
            return None;
        }
        let root = cached.hash.root();
        if self.execution_mode == ExecutionMode::Checked && root != self.state.canonical_hash() {
            return None;
        }
        Some(root)
    }

    pub(super) fn accepted_state_hash(
        &mut self,
        base_revision: StateRevision,
        events: &[CommittedEvent],
    ) -> Hash256 {
        if self.execution_mode == ExecutionMode::Search {
            self.committed_hash = None;
            return Hash256::ZERO;
        }
        let hash = match self.committed_hash.take() {
            Some(mut cached)
                if cached.revision == base_revision
                    && Arc::ptr_eq(&cached.initial_state, &self.initial_state) =>
            {
                Arc::make_mut(&mut cached.hash).refresh_after_batch(&self.state, events);
                cached.hash
            }
            _ => Arc::new(IncrementalStateHash::from_state(&self.state)),
        };
        let root = hash.root();
        // Prove every live update against the complete reference encoding,
        // including boundaries resumed across multiple work slices.
        if self.execution_mode == ExecutionMode::Checked {
            assert_eq!(root, self.state.canonical_hash(), "incremental commit hash");
        }
        self.committed_hash = Some(CommittedStateHash {
            revision: self.state.revision(),
            epoch: self.state.memo_epoch_value(),
            initial_state: self.initial_state.clone(),
            hash,
        });
        root
    }
}
