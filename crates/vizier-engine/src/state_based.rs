//! Repeated state-based action batches over game-owned state.
//!
//! Each derivation reads the state left by the previous complete batch. The
//! game owns applicable actions, simultaneous application, event causality and
//! continuation records. The shared procedure never yields inside a batch or
//! proceeds to priority/trigger placement: an empty derivation establishes the
//! fixed point at which the caller can take that next step.

use std::num::NonZeroUsize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateBasedProgress<C> {
    Complete(C),
    Yielded(C),
}

/// Apply complete batches until stable or the derivation budget is exhausted.
///
/// The final empty check consumes one budget unit, as in Magic's original
/// boundary procedure. Applying the last allowed batch therefore yields even
/// when the resulting state will be stable on the next check. No speculative
/// derivation runs beyond the budget. Resume with the returned continuation
/// and the same state; the game remains responsible for validating that pair.
///
/// The caller supplies a transaction: this procedure does not roll back a
/// failed application or publish any events itself.
///
/// # Errors
/// Propagates derivation or application failures without attempting more work.
pub fn advance<S, A, C, E>(
    state: &mut S,
    continuation: C,
    work_budget: NonZeroUsize,
    mut derive: impl FnMut(&S) -> Result<Vec<A>, E>,
    apply: impl FnMut(&mut S, &mut C, Vec<A>) -> Result<(), E>,
) -> Result<StateBasedProgress<C>, E> {
    let progress = advance_with_choices(
        state,
        continuation,
        work_budget,
        |state| derive(state).map(BatchDerivation::<_, std::convert::Infallible>::Actions),
        apply,
    )?;
    Ok(match progress {
        ChoiceProgress::Complete(continuation) => StateBasedProgress::Complete(continuation),
        ChoiceProgress::Yielded(continuation) => StateBasedProgress::Yielded(continuation),
        ChoiceProgress::Awaiting { choice, .. } => match choice {},
    })
}

/// A complete batch can require decisions before any of its actions apply.
pub enum BatchDerivation<A, Q> {
    Actions(Vec<A>),
    Awaiting(Q),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceProgress<C, Q> {
    Complete(C),
    Yielded(C),
    Awaiting { continuation: C, choice: Q },
}

/// Advance whole state-based batches, suspending before a choice-bearing batch.
/// Games retain the returned decision state and validate answers before resuming.
/// No application callback runs for an unresolved batch.
/// # Errors
/// Propagates derivation or application errors to the owning transaction.
pub fn advance_with_choices<S, A, C, Q, E>(
    state: &mut S,
    continuation: C,
    work_budget: NonZeroUsize,
    derive: impl FnMut(&S) -> Result<BatchDerivation<A, Q>, E>,
    apply: impl FnMut(&mut S, &mut C, Vec<A>) -> Result<(), E>,
) -> Result<ChoiceProgress<C, Q>, E> {
    let progress = crate::boundary::advance(
        state,
        crate::boundary::Continuation {
            phase: crate::boundary::Phase::StateBased,
            data: continuation,
        },
        work_budget,
        derive,
        apply,
        |_, _| Ok(crate::boundary::AfterStateBased::Complete),
    )?;
    Ok(match progress {
        ChoiceProgress::Complete(continuation) => ChoiceProgress::Complete(continuation.data),
        ChoiceProgress::Yielded(continuation) => ChoiceProgress::Yielded(continuation.data),
        ChoiceProgress::Awaiting {
            continuation,
            choice,
        } => ChoiceProgress::Awaiting {
            continuation: continuation.data,
            choice,
        },
    })
}
