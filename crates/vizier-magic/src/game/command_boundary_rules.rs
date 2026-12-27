//! Magic's boundary transaction on the shared rule interface.
//!
//! State checks, subgame/legend suspension and waiting-trigger preparation use
//! the common driver. Magic retains decision serialization and priority grants;
//! a completed placement pass returns to state checks before priority.
use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, MagicEventKind,
    StateBasedContinuation, stage_boundary_events,
};
use crate::game::triggers::ObservedTrigger;
use std::num::NonZeroUsize;
use vizier_engine::boundary::{AfterStateBased, Continuation, Phase, Rules, advance_rules};
use vizier_engine::state_based::{BatchDerivation, ChoiceProgress};
#[cfg(test)]
use {super::super::StateBasedProgress, std::convert::Infallible};

struct Work<'a, 'state, 'context, D, W> {
    transaction: &'a mut EventTransaction<'state>,
    context: &'a mut BoundaryContext<'context>,
    events: &'a mut Vec<CommittedEvent>,
    derive: D,
    waiting: W,
}
impl<'state, D, W, Q> Rules for Work<'_, 'state, '_, D, W>
where
    D: FnMut(
        &EventTransaction<'state>,
        &[ObservedTrigger],
    ) -> Result<BatchDerivation<MagicEventKind, Q>, EngineFault>,
    W: FnMut(
        &mut EventTransaction<'state>,
        &mut BoundaryContext<'_>,
        &mut Vec<CommittedEvent>,
        &mut StateBasedContinuation,
    ) -> Result<AfterStateBased<Q>, EngineFault>,
{
    type Action = MagicEventKind;
    type Causality = StateBasedContinuation;
    type Choice = Q;
    type Error = EngineFault;

    fn derive(&mut self) -> Result<BatchDerivation<MagicEventKind, Q>, EngineFault> {
        let _span = crate::state::profile::span("sba_derive");
        (self.derive)(self.transaction, self.context.observed_triggers)
    }
    fn apply(
        &mut self,
        continuation: &mut StateBasedContinuation,
        mutations: Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        let _span = crate::state::profile::span("sba_stage");
        let staged = stage_boundary_events(
            self.transaction,
            self.context,
            CauseRef::Event(continuation.parent),
            Some(continuation.parent),
            mutations,
        )?;
        continuation.parent = staged
            .last()
            .map(|event| event.sequence)
            .ok_or(EngineFault::EmptyStateBasedEvent)?;
        continuation.completed_iterations = continuation
            .completed_iterations
            .checked_add(1)
            .ok_or(EngineFault::StateBasedIterationOverflow)?;
        self.events.extend(staged);
        Ok(())
    }
    fn after_state_based(
        &mut self,
        continuation: &mut StateBasedContinuation,
    ) -> Result<AfterStateBased<Q>, EngineFault> {
        (self.waiting)(self.transaction, self.context, self.events, continuation)
    }
}

/// Existing serialized continuations remain game-owned. Subgame and legend
/// suspension precede trigger collection; placement suspends after preparation.
pub(super) enum Suspension {
    SubgameReturn,
    TriggerPlacement,
    Legend(Box<crate::game::state_based_choice::Choice>),
}

#[derive(Clone, Copy)]
pub(super) struct BoundaryPass {
    pub initial: bool,
    pub checked: bool,
    pub turn_start: Option<(super::PlayerId, super::CheckedI64)>,
}

pub(super) type BoundaryProgress = ChoiceProgress<StateBasedContinuation, Suspension>;

pub(super) fn advance_boundary_slice(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    events: &mut Vec<CommittedEvent>,
    continuation: StateBasedContinuation,
    work_budget: usize,
    pass: BoundaryPass,
) -> Result<BoundaryProgress, EngineFault> {
    let queries = context.queries;
    let mut resume_pass = pass.initial
        && matches!(
            transaction
                .state()
                .active_flow_context()
                .expect("active flow")
                .flow()
                .priority,
            crate::state::PriorityState::TriggerPlacement { .. }
        );
    let phase = if resume_pass {
        Phase::WaitingWork
    } else {
        Phase::StateBased
    };
    // The records that a check without an action leaves to forget.
    let forgotten = std::cell::RefCell::new(Vec::new());
    advance_slice(
        transaction,
        context,
        events,
        Continuation {
            phase,
            data: continuation,
        },
        work_budget,
        |transaction, waiting| {
            // Nothing else happens while an event body waits.
            if queries.pack.has_event_bodies()
                && crate::game::event_body::pending(queries.query(transaction.state()))
            {
                return Ok(BatchDerivation::Actions(Vec::new()));
            }
            // An initial transaction that preserves state-based inputs stays
            // settled. Checked execution still audits the full rule derivation.
            if pass.initial && transaction.preserves_state_based_inputs() && !pass.checked {
                return super::state_based::mutations_after(transaction, queries, false)
                    .map(BatchDerivation::Actions);
            }
            let preparation = super::state_based::preparatory_mutations(
                transaction.state(),
                queries,
                pass.checked,
            )?;
            if !preparation.is_empty() {
                return Ok(BatchDerivation::Actions(preparation));
            }
            match super::state_based::prepared_actions(
                transaction.state(),
                queries,
                pass.checked,
                waiting,
            )? {
                crate::game::state_based_choice::Derived::Pending(group) => Ok(
                    BatchDerivation::Awaiting(Suspension::Legend(Box::new(group))),
                ),
                crate::game::state_based_choice::Derived::Complete(mutations) => {
                    if super::state_based::deathtouch::only_forgets(&mutations) {
                        *forgotten.borrow_mut() = mutations;
                        return Ok(BatchDerivation::Actions(Vec::new()));
                    }
                    Ok(BatchDerivation::Actions(mutations))
                }
            }
        },
        |transaction, context, events, continuation| {
            let resuming = std::mem::take(&mut resume_pass);
            let forgets = forgotten.take();
            if !forgets.is_empty() {
                let staged = stage_boundary_events(
                    transaction,
                    context,
                    CauseRef::Event(continuation.parent),
                    Some(continuation.parent),
                    forgets,
                )?;
                if let Some(last) = staged.last() {
                    continuation.parent = last.sequence;
                }
                events.extend(staged);
            }
            if !resuming
                && transaction.state().instances.len() > 1
                && super::has_pending_return(transaction.state(), queries.pack)
            {
                return Ok(AfterStateBased::Awaiting(Suspension::SubgameReturn));
            }
            let mut tail = super::BoundaryTail {
                events: std::mem::take(events),
                observed_triggers: std::mem::take(context.observed_triggers),
                turn_start: pass.turn_start,
                parent: continuation.parent,
                observed_through: continuation.observed_through,
                priority_holder: None,
            };
            let placed =
                super::prepare_boundary_triggers(transaction, queries, &mut tail, resuming)?;
            *events = tail.events;
            *context.observed_triggers = tail.observed_triggers;
            continuation.parent = tail.parent;
            continuation.observed_through = tail.observed_through;
            if placed
                && super::can_place_boundary_triggers(transaction.state())
                && crate::game::trigger_placement::has_active_pass(
                    transaction.state(),
                    queries.pack,
                )
            {
                return Ok(AfterStateBased::Awaiting(Suspension::TriggerPlacement));
            }
            if placed {
                continuation.completed_iterations = continuation
                    .completed_iterations
                    .checked_add(1)
                    .ok_or(EngineFault::StateBasedIterationOverflow)?;
                Ok(AfterStateBased::Recheck)
            } else {
                Ok(AfterStateBased::Complete)
            }
        },
    )
}

fn advance_slice<Q>(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    events: &mut Vec<CommittedEvent>,
    continuation: Continuation<StateBasedContinuation>,
    work_budget: usize,
    derive: impl FnMut(
        &EventTransaction<'_>,
        &[ObservedTrigger],
    ) -> Result<BatchDerivation<MagicEventKind, Q>, EngineFault>,
    waiting: impl FnMut(
        &mut EventTransaction<'_>,
        &mut BoundaryContext<'_>,
        &mut Vec<CommittedEvent>,
        &mut StateBasedContinuation,
    ) -> Result<AfterStateBased<Q>, EngineFault>,
) -> Result<ChoiceProgress<StateBasedContinuation, Q>, EngineFault> {
    let budget = NonZeroUsize::new(work_budget).ok_or(EngineFault::ZeroStateBasedWorkBudget)?;
    let progress = advance_rules(
        &mut Work {
            transaction,
            context,
            events,
            derive,
            waiting,
        },
        continuation,
        budget,
    )?;
    Ok(match progress {
        ChoiceProgress::Complete(next) => ChoiceProgress::Complete(next.data),
        ChoiceProgress::Yielded(next) => ChoiceProgress::Yielded(next.data),
        ChoiceProgress::Awaiting {
            continuation,
            choice,
        } => ChoiceProgress::Awaiting {
            continuation: continuation.data,
            choice,
        },
    })
}

#[cfg(test)]
pub(in crate::game::command) fn advance_state_based_slice(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    events: &mut Vec<CommittedEvent>,
    continuation: StateBasedContinuation,
    work_budget: usize,
    mut derive: impl FnMut(&EventTransaction<'_>) -> Result<Vec<MagicEventKind>, EngineFault>,
) -> Result<StateBasedProgress, EngineFault> {
    let progress = advance_slice(
        transaction,
        context,
        events,
        Continuation {
            phase: Phase::StateBased,
            data: continuation,
        },
        work_budget,
        |transaction, _| derive(transaction).map(BatchDerivation::Actions),
        |_, _, _, _| Ok(AfterStateBased::<Infallible>::Complete),
    )?;
    Ok(match progress {
        ChoiceProgress::Complete(next) => StateBasedProgress::Complete(next),
        ChoiceProgress::Yielded(next) => StateBasedProgress::Yielded(next),
        ChoiceProgress::Awaiting { choice, .. } => match choice {},
    })
}
