//! An explicit, incomplete action policy for the first minimax prototype.

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use crate::{
    AnalysisHandle, HypotheticalPosition, SimulationAction, SimulationActionKind, SimulationError,
    SimulationEvaluationObservation, SimulationHorizonCompletion,
};

use super::{SearchActions, SearchPosition, SearchScore, SearchTransition};

#[path = "policy_actions.rs"]
mod actions;

/// Defers standalone mana activation, groups certified basic payment sources,
/// and stages only known basic colors matching remaining requirements. Unknown
/// source kinds remain. Sources are reconsidered after every
/// transition, preserving repeated colored costs. Finished payments commit first.
///
/// Cast copies use one representative per visible definition as an incomplete
/// heuristic, not an identity/value equivalence. Opponent-directed targets are
/// preferred when present; otherwise all original targets remain. Target
/// cancellation remains, and Pass is ordered first while awaiting stack resolution.
///
/// Combat damage is assigned one source at a time in a fixed order, retaining
/// every distribution for that source in the bounded generated prefix. This
/// removes source-order permutations; a truncated prefix stays incomplete.
/// Within search, staging a certified fixed basic source defers cancellation
/// until another payment root or announcement. Fresh roots retain cancellation.
/// This path-dependent omission does not alter or normalize the ordered payment.
/// This is a bot policy, not an assertion that omitted actions are illegal or
/// strategically dominated. Full production positions remain independently
/// usable by minimax, MCTS and other consumers without this wrapper.
#[derive(Clone)]
pub struct PrototypePolicyPosition {
    position: HypotheticalPosition,
    payment_cancel_deferred: bool,
    /// Keep the actor's own targets beside opponent-directed ones.
    own_targets: bool,
    /// Answer a payment with whole payments rather than its parts, so the
    /// action chosen can be sent to a live game, where a payer pays whole.
    whole_payments: bool,
}

impl PrototypePolicyPosition {
    #[must_use]
    pub const fn new(position: HypotheticalPosition) -> Self {
        Self {
            position,
            payment_cancel_deferred: false,
            own_targets: false,
            whole_payments: false,
        }
    }

    /// The same policy without its opponent-target preference. That
    /// preference assumes every targeted effect deals damage or counters, as
    /// in V8's closed profiles; pumps, Auras, untaps and theft target the
    /// actor's own objects.
    #[must_use]
    pub const fn with_own_targets(position: HypotheticalPosition) -> Self {
        Self {
            position,
            payment_cancel_deferred: false,
            own_targets: true,
            whole_payments: false,
        }
    }

    /// This policy answering a payment with whole payments: what a search
    /// whose chosen action a live game runs needs.
    #[must_use]
    pub const fn with_whole_payments(mut self) -> Self {
        self.whole_payments = true;
        self
    }

    #[must_use]
    pub const fn position(&self) -> &HypotheticalPosition {
        &self.position
    }

    fn defers_payment_cancel(
        &self,
        action: &SimulationAction,
        child: &HypotheticalPosition,
        horizon_cost: u16,
    ) -> Result<bool, SimulationError> {
        if horizon_cost != 0
            || !matches!(action.kind, SimulationActionKind::PaySource { .. })
            || child.horizon_completion() != Some(SimulationHorizonCompletion::ReversiblePayment)
        {
            return Ok(false);
        }
        // The typed native source command only stages into the existing payment
        // cursor. Its zero horizon certifies no committed-state/actor change.
        // Query the original parent only after a successful native continuation;
        // work-limited or non-payment actions do not incur a metadata query.
        Ok(self
            .position
            .basic_payment_options(std::slice::from_ref(action))?
            .is_some_and(|options| {
                options
                    .groups
                    .iter()
                    .any(|group| group.actions.contains(action))
            }))
    }
}

impl PrototypePolicyPosition {
    /// The planning-cycle key `position` has as a fresh root under this
    /// policy, which retains cancellation, without wrapping it.
    #[must_use]
    pub fn root_planning_cycle_key(position: &HypotheticalPosition) -> Option<Hash256> {
        planning_cycle_key(position, false)
    }
}

fn planning_cycle_key(position: &HypotheticalPosition, deferred: bool) -> Option<Hash256> {
    position.planning_cycle_key().map(|key| {
        let mut hash = CanonicalHasher::new(b"vizier-minimax-prototype-planning-v6");
        hash.hash(key);
        hash.bool(deferred);
        hash.finish()
    })
}

impl SearchPosition for PrototypePolicyPosition {
    type Action = SimulationAction;
    type Observation = SimulationEvaluationObservation;
    type Error = SimulationError;

    fn actor(&self) -> PlayerId {
        self.position.actor()
    }
    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore> {
        SearchPosition::terminal_score(&self.position, perspective)
    }
    fn observe(&self, viewer: PlayerId) -> Self::Observation {
        self.position.observe_for_evaluation(viewer)
    }

    fn evaluate<E: super::SearchEvaluator<Self::Observation> + ?Sized>(
        &self,
        evaluator: &E,
        perspective: PlayerId,
    ) -> SearchScore {
        super::evaluation::evaluate_hypothetical(&self.position, evaluator, perspective)
    }
    fn transposition_key(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-minimax-prototype-policy-v6");
        hash.hash(self.position.transposition_key());
        hash.bool(self.payment_cancel_deferred);
        hash.finish()
    }
    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        self.position.information_key(viewer)
    }
    fn planning_cycle_key(&self) -> Option<Hash256> {
        planning_cycle_key(&self.position, self.payment_cancel_deferred)
    }
    fn requires_horizon_completion(&self) -> bool {
        self.position.horizon_completion().is_some()
    }

    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        let mut available = SearchPosition::legal_actions(&self.position, limit)?;
        if self.whole_payments
            && available.actions.iter().any(|action| {
                matches!(
                    action.kind,
                    SimulationActionKind::PaySource { .. }
                        | SimulationActionKind::SpendFloating(_)
                        | SimulationActionKind::SacrificeForPayment(_)
                        | SimulationActionKind::RemoveCounterForPayment(_)
                )
            })
        {
            let completions = self
                .position
                .payment_completions(limit, WHOLE_PAYMENT_WORK)?;
            available = SearchActions {
                actions: completions.actions,
                complete: available.complete && completions.complete,
                enumeration_complete: available.enumeration_complete
                    && completions.enumeration_complete,
            };
        }
        // Preserve an entire bounded prefix of mana moves instead of turning
        // an incomplete generator result into a no-legal-action fault.
        if available
            .actions
            .iter()
            .all(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
        {
            return Ok(available);
        }
        let damage_source = first_damage_source(&available.actions);
        let omitted = actions::omissions(&self.position, &available.actions, self.own_targets)?;
        let before = available.actions.len();
        let keep = |action: &SimulationAction| {
            !omitted.contains(action)
                && match &action.kind {
                    SimulationActionKind::ActivateMana { .. } => false,
                    SimulationActionKind::CancelPayment => !self.payment_cancel_deferred,
                    SimulationActionKind::Damage(choices) => damage_source
                        .is_none_or(|source| choices.iter().all(|choice| choice.source == source)),
                    _ => true,
                }
        };
        let retained = available
            .actions
            .iter()
            .filter(|action| keep(action))
            .count();
        if retained != before {
            available.complete = false;
        }
        // An incomplete prefix might contain only irrelevant payment colors.
        // Keep that prefix if omissions would manufacture a no-legal-action result.
        if retained > 0 {
            available.actions.retain(keep);
        }
        let stack = self.position.horizon_completion()
            == Some(SimulationHorizonCompletion::StackResolution);
        available.actions.sort_by_key(|action| match action.kind {
            SimulationActionKind::CommitPayment => 0,
            SimulationActionKind::Pass if stack => 0,
            _ => 1,
        });
        Ok(available)
    }

    fn fork_after(
        &self,
        action: &Self::Action,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, Self::Error> {
        // Forced continuation is determined using the FULL production action
        // set, before wrapping. A filtered singleton never proves a forced pass.
        Ok(
            match SearchPosition::fork_after(&self.position, action, work_budget)? {
                SearchTransition::Complete {
                    position,
                    work_used,
                    horizon_cost,
                } => {
                    let payment_cancel_deferred =
                        self.defers_payment_cancel(action, &position, horizon_cost)?;
                    SearchTransition::Complete {
                        position: Self {
                            position,
                            payment_cancel_deferred,
                            own_targets: self.own_targets,
                            whole_payments: self.whole_payments,
                        },
                        work_used,
                        horizon_cost,
                    }
                }
                SearchTransition::WorkLimit { work_used } => {
                    SearchTransition::WorkLimit { work_used }
                }
                SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
            },
        )
    }
}

/// The rules work one whole payment may take while the payments that answer
/// a prompt are found.
const WHOLE_PAYMENT_WORK: u32 = 100_000;

fn first_damage_source(actions: &[SimulationAction]) -> Option<AnalysisHandle> {
    actions.iter().find_map(|action| match &action.kind {
        SimulationActionKind::Damage(choices) => choices.first().map(|choice| choice.source),
        _ => None,
    })
}
