//! Priority-boundary fixpoint over game-owned transactions.
//!
//! State-based actions finish before waiting triggers are placed. Placement can
//! itself change the state, so it requests another state check before priority.
//! Decisions suspend either stage. The caller owns retained decisions, rollback,
//! event causality and granting priority after completion.

use std::num::{NonZeroU64, NonZeroUsize};

use crate::state_based::{BatchDerivation, ChoiceProgress};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    StateBased,
    WaitingWork,
}

/// Retain the phase with game-owned causality and other continuation data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Continuation<C> {
    pub phase: Phase,
    pub data: C,
}

/// Result of processing waiting work after an empty state-based derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterStateBased<Q> {
    /// No waiting work remains. The caller may finish the boundary.
    Complete,
    /// A placement pass changed state; check actions and waiting work again.
    Recheck,
    /// A placement decision must be answered before the boundary can finish.
    Awaiting(Q),
}

/// Game-owned access to a boundary transaction and its registered rules.
///
/// The adapter borrows existing state and journals; no kernel match-state
/// container or serialized hook object is required. Associated types keep
/// actions, decisions, causality and failures in the owning game.
pub trait Rules {
    type Action;
    type Causality;
    type Choice;
    type Error;

    /// Derive one complete simultaneous batch, or its unanswered decisions.
    /// No rule-state mutation or event publication belongs in this read.
    /// # Errors
    /// Reports an invalid state or failed rule query.
    fn derive(&mut self) -> Result<BatchDerivation<Self::Action, Self::Choice>, Self::Error>;

    /// Apply the entire batch and advance its retained causality.
    /// # Errors
    /// The enclosing transaction must roll back a failed application.
    fn apply(
        &mut self,
        causality: &mut Self::Causality,
        actions: Vec<Self::Action>,
    ) -> Result<(), Self::Error>;

    /// Finish a waiting-work pass, suspend for its choice, or request a recheck.
    /// # Errors
    /// The enclosing transaction must roll back a failed placement pass.
    fn after_state_based(
        &mut self,
        causality: &mut Self::Causality,
    ) -> Result<AfterStateBased<Self::Choice>, Self::Error>;
}

/// Result of advancing the registered rules with their own retained data.
pub type Progress<R> = ChoiceProgress<Continuation<<R as Rules>::Causality>, <R as Rules>::Choice>;

/// A host-credit pause and an exhausted round limit have different owners.
/// A game must not turn a convergence failure into an ordinary host pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetProgress<C, Q> {
    Complete(C),
    Awaiting {
        continuation: C,
        choice: Q,
    },
    /// Credit was insufficient before the next indivisible round. No hook ran
    /// for that round and its price was not deducted.
    Yielded(C),
    /// All permitted rounds ran without establishing completion or a choice.
    /// This wins over credit exhaustion when both limits are reached together.
    RoundLimit(C),
}

pub type MeteredProgress<R> =
    BudgetProgress<Continuation<<R as Rules>::Causality>, <R as Rules>::Choice>;

/// Advance a boundary without yielding inside a simultaneous action batch.
///
/// One unit permits one state-based derivation and, if empty, its waiting-work
/// pass. A recheck consumes another unit. Even with the last unit, an empty
/// derivation may finish or suspend the boundary; a changed state must yield
/// before any further derivation. No priority callback runs inside this driver.
///
/// The game supplies its transaction as state access and its rules as hooks.
/// Returning `Recheck` commits the hook's complete placement pass, so resuming
/// from the returned state and continuation cannot repeat that pass.
///
/// # Errors
/// Propagates hook failures without further work. Rollback belongs to the
/// enclosing transaction.
pub fn advance_rules<R: Rules>(
    rules: &mut R,
    continuation: Continuation<R::Causality>,
    work_budget: NonZeroUsize,
) -> Result<Progress<R>, R::Error> {
    Ok(
        match advance_admitted(rules, continuation, work_budget, || true)? {
            BudgetProgress::Complete(continuation) => ChoiceProgress::Complete(continuation),
            BudgetProgress::Awaiting {
                continuation,
                choice,
            } => ChoiceProgress::Awaiting {
                continuation,
                choice,
            },
            BudgetProgress::Yielded(continuation) | BudgetProgress::RoundLimit(continuation) => {
                ChoiceProgress::Yielded(continuation)
            }
        },
    )
}

/// Advance whole boundary rounds while shared host credit covers their price.
///
/// A round includes a derivation and its complete simultaneous application, or
/// an empty derivation and the following waiting-work pass. Resuming in
/// `WaitingWork` charges only that pass as one round. The game chooses the price
/// for these bounded hooks; this is not instruction-level CPU metering.
///
/// `round_limit` is independent of host credit. It can enforce a game's remaining
/// convergence allowance. Exhausting it returns `RoundLimit`, even when credit
/// also runs out; the caller must interpret that limit rather than silently
/// replenish it. Completion or a decision on the last round still takes effect.
///
/// The caller owns retained phase/causality, decisions, cumulative convergence
/// accounting and transaction rollback. Successful charged rounds can be counted
/// from the credit difference divided by `round_price`. A choice-bearing round
/// is charged, but no unresolved batch is applied. Resume only after its answer.
/// # Errors
/// Propagates the first hook failure without further work. Its attempted round
/// remains charged; the enclosing transaction owns rollback of state and credit.
pub fn advance_rules_with_budget<R: Rules>(
    rules: &mut R,
    continuation: Continuation<R::Causality>,
    round_limit: NonZeroUsize,
    credit: &mut u64,
    round_price: NonZeroU64,
) -> Result<MeteredProgress<R>, R::Error> {
    advance_admitted(rules, continuation, round_limit, || {
        crate::work::spend(credit, round_price.get())
    })
}

fn advance_admitted<R: Rules>(
    rules: &mut R,
    mut continuation: Continuation<R::Causality>,
    round_limit: NonZeroUsize,
    mut admitted: impl FnMut() -> bool,
) -> Result<MeteredProgress<R>, R::Error> {
    for _ in 0..round_limit.get() {
        if !admitted() {
            return Ok(BudgetProgress::Yielded(continuation));
        }
        if continuation.phase == Phase::StateBased {
            let actions = match rules.derive()? {
                BatchDerivation::Actions(actions) => actions,
                BatchDerivation::Awaiting(choice) => {
                    return Ok(BudgetProgress::Awaiting {
                        continuation,
                        choice,
                    });
                }
            };
            if !actions.is_empty() {
                rules.apply(&mut continuation.data, actions)?;
                continue;
            }
            continuation.phase = Phase::WaitingWork;
        }
        match rules.after_state_based(&mut continuation.data)? {
            AfterStateBased::Complete => return Ok(BudgetProgress::Complete(continuation)),
            AfterStateBased::Recheck => continuation.phase = Phase::StateBased,
            AfterStateBased::Awaiting(choice) => {
                return Ok(BudgetProgress::Awaiting {
                    continuation,
                    choice,
                });
            }
        }
    }
    Ok(BudgetProgress::RoundLimit(continuation))
}

/// Callback adapter for [`advance_rules`]. It uses the same driver as game
/// rule implementations and preserves the existing closure-based entry point.
/// # Errors
/// Propagates rule failures; rollback belongs to the enclosing transaction.
pub fn advance<S, A, C, Q, E>(
    state: &mut S,
    continuation: Continuation<C>,
    work_budget: NonZeroUsize,
    derive: impl FnMut(&S) -> Result<BatchDerivation<A, Q>, E>,
    apply: impl FnMut(&mut S, &mut C, Vec<A>) -> Result<(), E>,
    after_state_based: impl FnMut(&mut S, &mut C) -> Result<AfterStateBased<Q>, E>,
) -> Result<ChoiceProgress<Continuation<C>, Q>, E> {
    advance_rules(
        &mut Callbacks {
            state,
            derive,
            apply,
            after_state_based,
            causality: std::marker::PhantomData,
        },
        continuation,
        work_budget,
    )
}

struct Callbacks<'a, S, D, A, W, C> {
    causality: std::marker::PhantomData<fn(C)>,
    state: &'a mut S,
    derive: D,
    apply: A,
    after_state_based: W,
}
impl<S, A, C, Q, E, D, B, W> Rules for Callbacks<'_, S, D, B, W, C>
where
    D: FnMut(&S) -> Result<BatchDerivation<A, Q>, E>,
    B: FnMut(&mut S, &mut C, Vec<A>) -> Result<(), E>,
    W: FnMut(&mut S, &mut C) -> Result<AfterStateBased<Q>, E>,
{
    type Action = A;
    type Causality = C;
    type Choice = Q;
    type Error = E;

    fn derive(&mut self) -> Result<BatchDerivation<A, Q>, E> {
        (self.derive)(self.state)
    }
    fn apply(&mut self, causality: &mut C, actions: Vec<A>) -> Result<(), E> {
        (self.apply)(self.state, causality, actions)
    }
    fn after_state_based(&mut self, causality: &mut C) -> Result<AfterStateBased<Q>, E> {
        (self.after_state_based)(self.state, causality)
    }
}
