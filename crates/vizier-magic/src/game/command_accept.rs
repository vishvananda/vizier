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
        let ends_turn = batch
            .events
            .iter()
            .any(|event| crate::game::turn_end::began(&event.kind));
        self.batches.push(batch);
        self.open_post_boundary_choices(meta, outcome_batch, ends_turn)
    }

    /// Search-only commit acknowledgment when `SuppressSearchEvents` is active:
    /// skips storing a `CommittedBatch` in `self.batches` because the caller
    /// immediately discards search history.
    #[inline]
    pub(super) fn accept_search_settled(
        &mut self,
        meta: MagicCommandMeta,
        base_revision: StateRevision,
        first_event: vizier_core::EventSeq,
        priority_cause: crate::game::PriorityGrantCause,
        ends_turn: bool,
    ) -> MagicOutcome {
        debug_assert_eq!(self.execution_mode, crate::ExecutionMode::Search);
        let outcome_batch = CommittedBatch {
            command: meta.command_id,
            actor: meta.actor,
            origin: meta.origin,
            base_revision,
            revision: self.state.revision,
            first_event,
            events: Vec::new(),
            result: CommittedResult::Applied,
            event_chain_hash: self.state.event_chain_hash,
            state_hash: vizier_core::Hash256::ZERO,
        };
        self.last_priority_grant_cause = priority_cause;
        self.had_committed_batch = true;
        self.open_post_boundary_choices(meta, outcome_batch, ends_turn)
    }

    fn open_post_boundary_choices(
        &mut self,
        meta: MagicCommandMeta,
        batch: CommittedBatch,
        ends_turn: bool,
    ) -> MagicOutcome {
        if self.in_flight.is_some()
            || matches!(self.state.status(), crate::state::MatchStatus::Ended { .. })
            || matches!(
                self.active_game().status,
                crate::state::GameInstanceStatus::Complete { .. }
            )
        {
            return MagicOutcome::Committed(batch);
        }
        let flow = self.active_flow();
        let stack = self.objects_in(self.location(crate::state::ZoneKind::Stack, None));
        let has_stack_abilities = !stack.is_empty()
            && stack.iter().any(|id| {
                self.state.objects().get(*id).is_some_and(|object| {
                    matches!(object.role, crate::state::ObjectRole::StackAbility(_))
                })
            });
        if !ends_turn
            && flow.stack.live_resolving().is_none()
            && flow.pending_triggers.is_empty()
            && !has_stack_abilities
            && !self.pack.has_event_bodies()
            && !crate::game::turn::in_opening_setup(&self.state)
        {
            return MagicOutcome::Committed(batch);
        }
        self.open_post_boundary_choices_slow(meta, batch, ends_turn, has_stack_abilities)
    }

    #[cold]
    #[inline(never)]
    fn open_post_boundary_choices_slow(
        &mut self,
        meta: MagicCommandMeta,
        batch: CommittedBatch,
        ends_turn: bool,
        abilities: bool,
    ) -> MagicOutcome {
        // A choice opened after accepting this boundary is answered against
        // the newly committed state, while its command identity still points
        // at the command that produced the boundary. Keep those two fences
        // distinct so a triggered choice can resume the stored command.
        let meta = MagicCommandMeta {
            base_revision: self.state.revision(),
            ..meta
        };
        if crate::game::turn::in_opening_setup(&self.state) {
            match crate::game::mulligan_choice::begin_pending(self, meta) {
                Ok(true) => return MagicOutcome::Committed(batch),
                Ok(false) => {}
                Err(error) => return faulted(error),
            }
        }
        if self.active_flow().stack.live_resolving().is_some()
            && (crate::game::resolution_object_set_choice::begin_pending_order(self, meta)
                || crate::game::resolution_staged_spell::begin_pending(self, meta)
                || crate::game::triggers::resolution_repetition::begin_pending(self, meta)
                || crate::game::resolution_payment_stage::begin_pending(self, meta))
        {
            return MagicOutcome::Committed(batch);
        }
        // No player gets priority in a turn or a combat phase that an effect
        // ends (724.1f and 724.2f).
        if ends_turn && let Some(outcome) = crate::game::turn_end::advance(self, meta) {
            return match outcome {
                error @ (MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)) => error,
                _ => MagicOutcome::Committed(batch),
            };
        }
        // Modes and targets are choices on stack abilities. Ordering applies
        // to the waiting queue even when no ability has reached the stack.
        if abilities {
            match super::trigger_modes::draw_pending(self, meta) {
                Ok(true) => return MagicOutcome::Committed(batch),
                Ok(false) => {}
                Err(error) => return faulted(error),
            }
            match super::trigger_modes::begin_pending(self, meta) {
                Ok(Some(outcome)) => return outcome,
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
        }
        if !self.active_flow().pending_triggers.is_empty() {
            match crate::game::trigger_order::begin_pending(self, meta) {
                Ok(true) => return MagicOutcome::Committed(batch),
                Ok(false) => {}
                Err(error) => return faulted(error),
            }
        }
        if abilities {
            match crate::game::random_targets::draw_pending(self, meta) {
                Ok(true) => return MagicOutcome::Committed(batch),
                Ok(false) => {}
                Err(error) => return faulted(error),
            }
            self.begin_pending_trigger_target(meta);
        }
        // An event body resolves before any player gets priority.
        if self.pack.has_event_bodies()
            && self.in_flight.is_none()
            && self.active_flow().stack.resolving.is_none()
            && let Some(body) = crate::game::event_body::on_stack(self.rules_query())
        {
            let resolved = self
                .batches
                .iter()
                .rev()
                .take_while(|committed| committed.command == meta.command_id)
                .count();
            if resolved >= crate::game::event_body::MAXIMUM_BATCHES_PER_COMMAND {
                return faulted(crate::game::EngineFault::StateBasedIterationOverflow);
            }
            return self.resolve_top(meta, body);
        }
        MagicOutcome::Committed(batch)
    }
}
