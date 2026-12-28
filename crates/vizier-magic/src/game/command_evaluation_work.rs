//! Reuse the boundary journal for private interpreter slices and decision commits.

use super::{
    BoundaryTail, MAXIMUM_BOUNDARY_EVENTS, MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    boundary_observed_trigger, enqueue_observed_triggers, mana_activation_triggers,
    restore_observed_triggers, stage_initial_mutations, transaction,
};
use crate::game::command::{InitialMutation, InitialPlan, ResolutionDecision, faulted};
use crate::game::{BoundaryWork, EngineFault, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, ObjectReference, RulesSource};

impl MagicEngine {
    pub(in crate::game) fn append_evaluation_initial(
        &self,
        work: &mut BoundaryWork,
        source: RulesSource,
        initial: InitialPlan,
    ) -> Result<(), EngineFault> {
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
            &initial.mana_activations,
        )?;
        // A payment of the resolution can tap permanents for mana.
        if (self.pack.has_mana_activation_triggers() || !journal.state().effects().is_empty())
            && (!initial.mana_activations.is_empty()
                || staged.events.iter().any(|event| {
                    matches!(
                        &event.kind,
                        crate::state::MagicEventKind::ObjectCreated { object, .. }
                            if matches!(object.role, crate::state::ObjectRole::StackAbility(_))
                    )
                }))
        {
            mana_activation_triggers::collect(
                journal.state(),
                self.query_environment(),
                &initial.mana_activations,
                &staged.events,
                &mut observed,
            )?;
        }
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

    /// The slices of a resolution can cast a spell before they ask for a
    /// decision.
    fn append_priority_withdrawal(&self, work: &mut BoundaryWork) -> Result<(), EngineFault> {
        let query = self.query_environment().query(&work.working_state);
        let Some(event) =
            crate::game::command::resolution_pause::withdraw_priority(&work.working_state, query)
        else {
            return Ok(());
        };
        let object = work
            .evaluation
            .as_ref()
            .map(|evaluation| evaluation.object)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        self.append_evaluation_initial(
            work,
            RulesSource::Object(ObjectReference::Live(object)),
            InitialPlan {
                lifelink: Vec::new(),
                mutations: vec![InitialMutation::Events(vec![event])],
                mana_activations: Vec::new(),
            },
        )
    }

    pub(in crate::game) fn commit_evaluation_work_choice(
        &mut self,
        mut work: BoundaryWork,
        decision: ResolutionDecision,
    ) -> MagicOutcome {
        if work.events.is_empty() {
            return self.open_event_free_work_choice(&work, decision);
        }
        if let Err(error) = self.append_priority_withdrawal(&mut work) {
            return faulted(error);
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
        // An outcome can read the waiting request through the engine, so the
        // cursor waits in the engine before the outcome is formed.
        self.in_flight = Some(cursor.clone());
        crate::game::resolution_evaluation::pending_outcome(self, &cursor)
    }
}
