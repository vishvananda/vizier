//! Commit acknowledgments and choices opened after a complete rules boundary.

use super::{
    CommittedBatch, CommittedEvent, CommittedResult, MagicCommandMeta, MagicEngine, MagicOutcome,
    StateRevision, faulted,
};

impl MagicEngine {
    pub(super) fn accept_events(
        &mut self,
        meta: MagicCommandMeta,
        base_revision: StateRevision,
        events: Vec<CommittedEvent>,
    ) -> MagicOutcome {
        let state_hash = self.accepted_state_hash(base_revision, &events);
        let batch = CommittedBatch {
            command: meta.command_id,
            actor: meta.actor,
            origin: meta.origin,
            base_revision,
            revision: self.state.revision,
            first_event: events[0].sequence,
            events,
            result: CommittedResult::Applied,
            event_chain_hash: self.state.event_chain_hash,
            state_hash,
        };
        // A search reads the batch from the engine and clears it after the
        // command; the outcome it gets carries the batch without its events,
        // which it never reads, rather than a copy of every event.
        let outcome_batch = if self.execution_mode == crate::ExecutionMode::Search {
            CommittedBatch {
                command: batch.command,
                actor: batch.actor,
                origin: batch.origin,
                base_revision: batch.base_revision,
                revision: batch.revision,
                first_event: batch.first_event,
                events: Vec::new(),
                result: batch.result,
                event_chain_hash: batch.event_chain_hash,
                state_hash: batch.state_hash,
            }
        } else {
            batch.clone()
        };
        self.last_priority_grant_cause = Self::priority_grant_cause_from(&batch.events);
        self.had_committed_batch = true;
        self.batches.push(batch);
        self.open_post_boundary_choices(meta, outcome_batch)
    }

    fn open_post_boundary_choices(
        &mut self,
        meta: MagicCommandMeta,
        batch: CommittedBatch,
    ) -> MagicOutcome {
        // A choice opened after accepting this boundary is answered against
        // the newly committed state, while its command identity still points
        // at the command that produced the boundary. Keep those two fences
        // distinct so a triggered choice can resume the stored command.
        let meta = MagicCommandMeta {
            base_revision: self.state.revision(),
            ..meta
        };
        if matches!(self.state.status(), crate::state::MatchStatus::Ended { .. })
            || matches!(
                self.active_game().status,
                crate::state::GameInstanceStatus::Complete { .. }
            )
        {
            return MagicOutcome::Committed(batch);
        }
        match crate::game::mulligan_choice::begin_pending(self, meta) {
            Ok(true) => return MagicOutcome::Committed(batch),
            Ok(false) => {}
            Err(error) => return faulted(error),
        }
        if !crate::game::resolution_object_set_choice::begin_pending_order(self, meta)
            && !crate::game::resolution_staged_spell::begin_pending(self, meta)
            && !crate::game::triggers::resolution_repetition::begin_pending(self, meta)
            && !crate::game::resolution_payment_stage::begin_pending(self, meta)
        {
            match super::trigger_modes::begin_pending(self, meta) {
                Ok(Some(outcome)) => return outcome,
                Ok(None) => match crate::game::trigger_order::begin_pending(self, meta) {
                    Ok(false) => self.begin_pending_trigger_target(meta),
                    Ok(true) => {}
                    Err(error) => return faulted(error),
                },
                Err(error) => return faulted(error),
            }
        }
        MagicOutcome::Committed(batch)
    }
}
