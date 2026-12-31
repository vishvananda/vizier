//! Protocol planning is distinct from committed production rules progress.

/// What a transition costs a search horizon. Reversible planning commits
/// no event. A priority hand-off is a pass that only gives the other player
/// the move, in the same step with the same stack: the game has not moved
/// on, so a horizon counts it no more than the planning before it, and the
/// other player's reply is read at the depth the pass was. Anything else is
/// progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationHorizonCost {
    ReversiblePlanning,
    PriorityHandoff,
    Committed,
}

impl SimulationHorizonCost {
    #[must_use]
    pub const fn units(self) -> u16 {
        match self {
            Self::ReversiblePlanning | Self::PriorityHandoff => 0,
            Self::Committed => 1,
        }
    }
}

use super::HypotheticalPosition;
use crate::MagicOutcome;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use vizier_core::{CanonicalHasher, Hash256};

impl HypotheticalPosition {
    /// Opt-in path equivalence for settled and pending reversible planning.
    /// This is a full private hypothesis-state key, never a public observation
    /// key or a replacement for the stricter transposition identity.
    #[must_use]
    pub fn planning_cycle_key(&self) -> Option<Hash256> {
        if !self.planning_certified || self.semantic_pending.is_some() {
            return None;
        }
        let pending = if let Some(cursor) = &self.engine.in_flight {
            if !self.requires_planning_completion() {
                return None;
            }
            Some(cursor.reversible_planning_hash()?)
        } else {
            None
        };
        let mut hash = CanonicalHasher::new(b"vizier-hypothesis-planning-cycle-v2");
        hash.u64(self.id);
        hash.hash(self.engine.pack.canonical_hash());
        hash.hash(self.state_hash());
        hash.bool(self.prior_commitment.is_some());
        if let Some(prior) = self.prior_commitment {
            hash.hash(prior);
        }
        hash.u64(self.root_bindings.len() as u64);
        for (handle, object) in self.root_bindings.iter() {
            hash.u64(handle.0);
            hash.u32(object.slot);
            hash.u32(object.generation);
        }
        hash.bool(pending.is_some());
        if let Some(pending) = pending {
            hash.hash(pending);
        }
        // The strict TT retains protocol identity; path-cycle policy alone uses
        // this certified exact private state and ordered planning commitment.
        Some(hash.finish())
    }

    /// Certifies this position's payment source classes, as a root staged
    /// through production is: identical sources then pay as one class
    /// rather than one plan each. A root built by the search or by a bench
    /// from a production engine calls this once.
    pub fn certify_planning(&mut self) {
        self.planning_certified = true;
    }

    #[must_use]
    pub fn requires_planning_completion(&self) -> bool {
        self.planning_certified
            && self.semantic_pending.is_none()
            && self.engine.in_flight.as_ref().is_some_and(|cursor| {
                (matches!(
                    cursor.subject,
                    InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
                ) && (matches!(cursor.stage, InFlightStage::Payment(_))
                    || (self.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1
                        && matches!(cursor.stage, InFlightStage::Targets { .. }))))
                    || (self.profile.supports_abilities()
                        && matches!(cursor.subject, InFlightSubject::ActivatedAbility(_))
                        && matches!(cursor.stage, InFlightStage::Targets { .. }))
            })
    }
}

/// Only these pre-transition facts participate in planning-cost classification.
/// Keeping them by value lets an owned forced continuation reuse its engine.
pub(super) struct PlanningOrigin {
    certified: bool,
    actor: vizier_core::PlayerId,
    semantic_pending: bool,
    requires_completion: bool,
    /// The priority window a pass of priority may hand over; nothing for
    /// any other command.
    handoff: Option<PriorityWindow>,
}

/// The priority window a position is in: who has the move, in which step
/// of which turn, with how much on the stack. A pass that leaves all of
/// that as it was but gives the move to another player has only handed
/// priority over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PriorityWindow {
    actor: vizier_core::PlayerId,
    turn: u64,
    step_ordinal: u64,
    stack: usize,
}

impl PriorityWindow {
    pub(crate) fn of(position: &HypotheticalPosition) -> Self {
        let turn = &position.engine.active_flow().turn;
        Self {
            actor: position.actor(),
            turn: turn.ordinal,
            step_ordinal: turn.step_ordinal,
            stack: position.stack_size(),
        }
    }

    /// Whether `after` is this window with the move given away: nothing in
    /// flight, the same step and stack, another player to act.
    pub(crate) fn handed_over(&self, after: &HypotheticalPosition) -> bool {
        self.same_window(after) && after.actor() != self.actor
    }

    /// Whether `after` is this window with the move kept: nothing in
    /// flight, the same step and stack, the same player to act.
    pub(crate) fn kept(&self, after: &HypotheticalPosition) -> bool {
        self.same_window(after) && after.actor() == self.actor
    }

    fn same_window(&self, after: &HypotheticalPosition) -> bool {
        after.engine.in_flight.is_none() && {
            let turn = &after.engine.active_flow().turn;
            (turn.ordinal, turn.step_ordinal, after.stack_size())
                == (self.turn, self.step_ordinal, self.stack)
        }
    }
}

impl PlanningOrigin {
    pub(super) fn capture(before: &HypotheticalPosition, pass: bool) -> Self {
        Self {
            certified: before.planning_certified,
            actor: before.actor(),
            semantic_pending: before.semantic_pending.is_some(),
            requires_completion: before.requires_planning_completion(),
            handoff: pass.then(|| PriorityWindow::of(before)),
        }
    }

    /// Reversible planning commits no event: the state after is the state
    /// before, and only the in-flight cursor moved.
    pub(super) fn horizon_cost(
        &self,
        after: &HypotheticalPosition,
        outcome: &MagicOutcome,
        state_changed: bool,
    ) -> SimulationHorizonCost {
        if self.certified
            && after.planning_certified
            && !state_changed
            && self.actor == after.actor()
            && !self.semantic_pending
            && after.semantic_pending.is_none()
            && match outcome {
                MagicOutcome::SuspendedPayment(_) | MagicOutcome::Suspended(_) => {
                    after.requires_planning_completion()
                }
                MagicOutcome::DecisionAborted => {
                    self.requires_completion && after.engine.in_flight.is_none()
                }
                _ => false,
            }
        {
            SimulationHorizonCost::ReversiblePlanning
        } else if matches!(outcome, MagicOutcome::Committed(_))
            && self.handoff.is_some_and(|window| window.handed_over(after))
        {
            SimulationHorizonCost::PriorityHandoff
        } else {
            SimulationHorizonCost::Committed
        }
    }

    /// Horizon cost for staging one payment part without building a full
    /// `PendingManaPaymentDecision`.
    pub(super) fn horizon_cost_for_staged_payment(
        &self,
        after: &HypotheticalPosition,
    ) -> SimulationHorizonCost {
        if self.certified
            && after.planning_certified
            && self.actor == after.actor()
            && !self.semantic_pending
            && after.semantic_pending.is_none()
            && after.requires_planning_completion()
        {
            SimulationHorizonCost::ReversiblePlanning
        } else {
            SimulationHorizonCost::Committed
        }
    }
}
