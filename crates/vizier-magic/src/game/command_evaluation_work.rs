//! Reuse the boundary journal for private interpreter slices and decision commits.

use super::{
    BoundaryTail, MAXIMUM_BOUNDARY_EVENTS, MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    boundary_observed_trigger, enqueue_observed_triggers, restore_observed_triggers,
    stage_initial_mutations, transaction,
};
use crate::game::command::{InitialPlan, ResolutionDecision, faulted};
use crate::game::{BoundaryWork, EngineFault, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, RulesSource};

impl MagicEngine {
    pub(in crate::game) fn append_evaluation_initial(
        &self,
        work: &mut BoundaryWork,
        source: RulesSource,
        initial: InitialPlan,
    ) -> Result<(), EngineFault> {
        if !initial.mana_activations.is_empty() {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        let mut observed = restore_observed_triggers(&self.pack, work.observed_triggers.clone())?;
        let mut journal = transaction(
            &mut work.working_state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let staged = stage_initial_mutations(
            &mut journal,
            self.query_environment(),
            &mut observed,
            source,
            work.parent
                .map_or(CauseRef::Command(work.meta.command_id), CauseRef::Event),
            initial.mutations,
        )?;
        if staged.turn_start.is_some()
            || staged.priority_holder.is_some()
            || work
                .events
                .len()
                .checked_add(staged.events.len())
                .is_none_or(|len| len > MAXIMUM_BOUNDARY_EVENTS)
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        journal.persist_slice();
        work.events.extend(staged.events);
        work.parent = work.events.last().map(|event| event.sequence);
        work.observed_triggers = observed
            .into_iter()
            .map(boundary_observed_trigger)
            .collect();
        Ok(())
    }

    pub(in crate::game) fn commit_evaluation_work_choice(
        &mut self,
        mut work: BoundaryWork,
        decision: ResolutionDecision,
    ) -> MagicOutcome {
        if work.events.is_empty() {
            return self.open_event_free_work_choice(&work, decision);
        }
        let base_revision = self.state.revision;
        let result = (|| {
            let mut journal = transaction(
                &mut work.working_state,
                MAXIMUM_EVENT_TRANSACTION_ENTRIES,
                self.execution_mode,
            );
            let mut tail = BoundaryTail {
                observed_through: work.observed_through,
                events: work.events,
                observed_triggers: restore_observed_triggers(&self.pack, work.observed_triggers)?,
                turn_start: None,
                parent: work.parent.ok_or(EngineFault::EmptyEventTransaction)?,
                priority_holder: None,
            };
            enqueue_observed_triggers(&mut journal, self.query_environment(), &mut tail)?;
            let cursor = journal
                .commit_with(|state| {
                    decision
                        .into_cursor(state, work.meta)
                        .map_err(|_| crate::state::EventApplyError::Precondition)
                })
                .map_err(|_| EngineFault::EventApply)?;
            Ok((cursor, tail.events))
        })();
        let (cursor, events) = match result {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.state = work.working_state;
        crate::state::forget_derived(&self.state);
        self.in_flight = Some(cursor);
        self.accept_events(work.meta, base_revision, events)
    }

    fn open_event_free_work_choice(
        &mut self,
        work: &BoundaryWork,
        decision: ResolutionDecision,
    ) -> MagicOutcome {
        let mut cursor = match decision.into_cursor(&self.state, work.meta) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if let Some(revision) = work
            .evaluation
            .as_ref()
            .and_then(|value| value.last_decision_revision)
        {
            let Some(next) = revision.0.checked_add(1) else {
                return faulted(EngineFault::DecisionRevisionOverflow);
            };
            cursor.decision_revision = cursor
                .decision_revision
                .max(vizier_core::StateRevision(next));
            cursor.refresh_hash();
        }
        let outcome = crate::game::resolution_evaluation::pending_outcome(self, &cursor);
        self.in_flight = Some(cursor);
        outcome
    }
}
