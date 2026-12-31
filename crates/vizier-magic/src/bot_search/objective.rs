//! A turn objective: one player must win by the end of a given turn.

use vizier_core::{Hash256, PlayerId};

use crate::{SimulationDecision, SimulationError, SimulationEvaluationObservation};

use super::{DecisionPosition, SearchActions, SearchPosition, SearchScore, SearchTransition};

/// `player` must win by the end of turn `last_turn`. For search, a position
/// past that turn has ended: a loss for `player` and a win for everyone
/// else, however the rules would go on. A win after the deadline, such as an
/// opponent's later empty-library draw, therefore does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnObjective {
    pub player: PlayerId,
    pub last_turn: u64,
}

/// A decision position searched under an optional turn objective.
#[derive(Clone)]
pub struct ObjectivePosition {
    position: DecisionPosition,
    objective: Option<TurnObjective>,
}

impl ObjectivePosition {
    /// The decision position this one searches under its objective.
    #[must_use]
    pub const fn decision_position(&self) -> &DecisionPosition {
        &self.position
    }

    #[must_use]
    pub const fn new(position: DecisionPosition, objective: Option<TurnObjective>) -> Self {
        Self {
            position,
            objective,
        }
    }

    #[must_use]
    pub const fn position(&self) -> &DecisionPosition {
        &self.position
    }

    /// The objective's result once its turn has passed.
    fn expired(&self, perspective: PlayerId) -> Option<SearchScore> {
        let objective = self.objective?;
        (self.position.position().turn_ordinal() > objective.last_turn).then_some(
            if perspective == objective.player {
                SearchScore::LOSS
            } else {
                SearchScore::WIN
            },
        )
    }
}

impl SearchPosition for ObjectivePosition {
    type Action = SimulationDecision;
    type Observation = SimulationEvaluationObservation;
    type Error = SimulationError;

    fn actor(&self) -> PlayerId {
        self.position.actor()
    }
    fn action_commitment(&self, action: &Self::Action) -> u8 {
        self.position.action_commitment(action)
    }
    fn census_label(&self, action: &Self::Action) -> Option<String> {
        self.position.census_label(action)
    }
    fn pass_through(
        &self,
        work_budget: u32,
    ) -> Result<Option<SearchTransition<Self>>, Self::Error> {
        Ok(self
            .position
            .pass_through(work_budget)?
            .map(|transition| match transition {
                SearchTransition::Complete {
                    position,
                    work_used,
                    horizon_cost,
                } => SearchTransition::Complete {
                    position: Self::new(position, self.objective),
                    work_used,
                    horizon_cost,
                },
                SearchTransition::WorkLimit { work_used } => {
                    SearchTransition::WorkLimit { work_used }
                }
                SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
            }))
    }
    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore> {
        self.expired(perspective)
            .or_else(|| self.position.terminal_score(perspective))
    }
    fn observe(&self, viewer: PlayerId) -> Self::Observation {
        self.position.observe(viewer)
    }
    fn evaluate<E: super::SearchEvaluator<Self::Observation> + ?Sized>(
        &self,
        evaluator: &E,
        perspective: PlayerId,
    ) -> SearchScore {
        self.position.evaluate(evaluator, perspective)
    }
    fn transposition_key(&self) -> Hash256 {
        self.position.transposition_key()
    }
    fn fast_transposition_key(&self) -> Hash256 {
        // The objective is fixed for this search. Both keys include the turn.
        self.position.fast_transposition_key()
    }
    fn proof_key(&self) -> Hash256 {
        self.position.proof_key()
    }
    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        self.position.information_key(viewer)
    }
    fn planning_cycle_key(&self) -> Option<Hash256> {
        self.position.planning_cycle_key()
    }
    fn requires_horizon_completion(&self) -> bool {
        self.position.requires_horizon_completion()
    }
    fn resource_loop_witness(&self, player: PlayerId) -> Option<(Hash256, Vec<u32>)> {
        self.position.resource_loop_witness(player)
    }
    fn arrival(&self) -> Option<(u64, u32)> {
        self.position.arrival()
    }
    fn loop_step_of(&self, action: &Self::Action) -> Option<(u64, u32)> {
        self.position.loop_step_of(action)
    }
    fn assume_unbounded_resources(
        &self,
        player: PlayerId,
        kinds: &[usize],
        loop_steps: &[(u64, u32)],
    ) -> Option<Self> {
        self.position
            .assume_unbounded_resources(player, kinds, loop_steps)
            .map(|position| Self::new(position, self.objective))
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.position.legal_actions(limit)
    }
    fn legal_actions_after(
        &self,
        already: usize,
        limit: usize,
    ) -> Result<Option<vizier_search::SearchActionTail<Self::Action>>, Self::Error> {
        self.position.legal_actions_after(already, limit)
    }
    fn quiescent_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.position.quiescent_actions(limit)
    }
    fn fork_after(
        &self,
        action: &Self::Action,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, Self::Error> {
        Ok(match self.position.fork_after(action, work_budget)? {
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => SearchTransition::Complete {
                position: Self::new(position, self.objective),
                work_used,
                horizon_cost,
            },
            SearchTransition::WorkLimit { work_used } => SearchTransition::WorkLimit { work_used },
            SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
        })
    }
}
