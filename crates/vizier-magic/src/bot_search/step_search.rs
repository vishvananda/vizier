use super::{
    BeliefSearchReport, PrototypePolicyPosition, SearchError, SearchEvaluator, SearchLimits,
    SearchPosition,
};
use vizier_core::PlayerId;

/// Search whole root decisions and then Magic's step policy with whole payments.
///
/// # Errors
/// Reports invalid budgets, incompatible worlds or position failures.
pub fn belief_mcts_steps<P, E>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    limits: SearchLimits,
    steps: impl Fn(&P) -> crate::HypotheticalPosition,
) -> Result<BeliefSearchReport<crate::SimulationDecision>, SearchError<crate::SimulationError>>
where
    P: SearchPosition<
            Action = crate::SimulationDecision,
            Observation = crate::SimulationEvaluationObservation,
            Error = crate::SimulationError,
        >,
    E: SearchEvaluator<crate::SimulationEvaluationObservation>,
{
    vizier_search::belief_mcts_steps(worlds, evaluator, perspective, limits, |position| {
        PrototypePolicyPosition::with_own_targets(steps(position)).with_whole_payments()
    })
}
