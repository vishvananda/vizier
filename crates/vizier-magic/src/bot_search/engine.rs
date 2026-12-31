//! Search adapter for an independently initialized production engine.

use vizier_core::{Hash256, PlayerId};

use crate::{
    HypotheticalPosition, SimulationAction, SimulationError, SimulationEvaluationObservation,
    SimulationTransition,
};

use super::{SearchActions, SearchPosition, SearchScore, SearchTransition};

impl SearchPosition for HypotheticalPosition {
    type Action = SimulationAction;
    type Observation = SimulationEvaluationObservation;
    type Error = SimulationError;

    fn actor(&self) -> PlayerId {
        Self::actor(self)
    }

    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore> {
        self.terminal().map(|terminal| {
            if terminal.winners.is_empty() {
                SearchScore::DRAW
            } else if terminal.winners.contains(&perspective) {
                SearchScore::WIN
            } else {
                SearchScore::LOSS
            }
        })
    }

    fn observe(&self, viewer: PlayerId) -> SimulationEvaluationObservation {
        self.observe_for_evaluation(viewer)
    }

    fn evaluate<E: super::SearchEvaluator<Self::Observation> + ?Sized>(
        &self,
        evaluator: &E,
        perspective: PlayerId,
    ) -> SearchScore {
        super::evaluation::evaluate_hypothetical(self, evaluator, perspective)
    }

    fn transposition_key(&self) -> Hash256 {
        Self::transposition_key(self)
    }

    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        Self::information_key(self, viewer)
    }

    fn planning_cycle_key(&self) -> Option<Hash256> {
        Self::planning_cycle_key(self)
    }

    fn requires_horizon_completion(&self) -> bool {
        self.horizon_completion().is_some()
    }

    fn legal_actions(
        &self,
        limit: usize,
    ) -> Result<SearchActions<SimulationAction>, SimulationError> {
        let result = Self::legal_actions(self, limit)?;
        Ok(SearchActions {
            actions: result.actions,
            complete: result.complete,
            enumeration_complete: result.enumeration_complete,
        })
    }

    fn fork_after(
        &self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, SimulationError> {
        let first = match Self::fork_after(self, action, work_budget)? {
            SimulationTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => (position, work_used, horizon_cost.units()),
            SimulationTransition::WorkLimit { work_used } => {
                return Ok(SearchTransition::WorkLimit { work_used });
            }
            SimulationTransition::Illegal { work_used } => {
                return Ok(SearchTransition::Illegal { work_used });
            }
        };
        advance_forced(first.0, first.1, first.2, work_budget)
    }
}

pub(super) fn advance_forced(
    position: HypotheticalPosition,
    used: u32,
    horizon_cost: u16,
    budget: u32,
) -> Result<SearchTransition<HypotheticalPosition>, SimulationError> {
    advance_forced_until_step(position, used, horizon_cost, budget, None)
}

/// A temporal horizon stops at the next rules step even when all the
/// intervening choices are forced. Collapsing past that boundary makes
/// spending the last card compare a later draw/combat with retaining it.
pub(super) fn advance_forced_until_step(
    mut position: HypotheticalPosition,
    mut used: u32,
    mut horizon_cost: u16,
    budget: u32,
    starting_step: Option<u64>,
) -> Result<SearchTransition<HypotheticalPosition>, SimulationError> {
    let _span = crate::state::profile::span("advance_forced");
    for _ in 0..64 {
        if position.terminal().is_some()
            || starting_step.is_some_and(|step| position.step_ordinal() != Some(step))
        {
            return Ok(SearchTransition::Complete {
                position,
                work_used: used,
                horizon_cost,
            });
        }
        // The offers answer most transitions without the actions: anything
        // besides a pass is a second legal action, so nothing is forced, and
        // a pass alone is the one action.
        let offered = if forced_pass_fast() {
            position.pass_offers()
        } else {
            None
        };
        if offered.is_none()
            && forced_pass_fast()
            && position.vanilla_combat_choice_not_forced()
        {
            if cfg!(test) || forced_pass_verified() {
                let actions = position.legal_actions(2)?;
                assert!(
                    !actions.complete || actions.actions.len() > 1,
                    "vanilla combat non-forced shortcut saw a singleton: {:?}",
                    actions.actions
                );
            }
            return Ok(SearchTransition::Complete {
                position,
                work_used: used,
                horizon_cost,
            });
        }
        if offered == Some(false) {
            if cfg!(test) || forced_pass_verified() {
                let actions = position.legal_actions(crate::MAX_SIMULATION_ACTIONS)?;
                assert!(
                    !actions.complete || actions.actions.len() > 1,
                    "an offer besides a pass is not a second legal action: {:?}",
                    actions.actions
                );
            }
            return Ok(SearchTransition::Complete {
                position,
                work_used: used,
                horizon_cost,
            });
        }
        let passing = offered == Some(true);
        if passing && (cfg!(test) || forced_pass_verified()) {
            let actions = position.legal_actions(2)?;
            assert!(
                actions.complete
                    && matches!(
                        actions.actions.as_slice(),
                        [action] if action.kind == crate::SimulationActionKind::Pass
                    ),
                "a lone pass offer is not the lone legal action: {:?}",
                actions.actions
            );
        }
        let actions = if passing {
            crate::SimulationActions {
                actions: vec![crate::SimulationAction {
                    player: position.actor(),
                    kind: crate::SimulationActionKind::Pass,
                }],
                complete: true,
                enumeration_complete: true,
            }
        } else {
            position.legal_actions(2)?
        };
        if !actions.complete || actions.actions.len() != 1 {
            return Ok(SearchTransition::Complete {
                position,
                work_used: used,
                horizon_cost,
            });
        }
        // A complete singleton is a forced continuation, not an opponent policy
        // shortcut. Incomplete/pruned lists never justify skipping a decision.
        let remaining = budget
            .checked_sub(used)
            .ok_or(SimulationError::WorkBudget)?;
        if remaining == 0 {
            break;
        }
        if forced_trace() {
            let view = position.engine().project(position.actor());
            eprintln!(
                "FORCED turn {} {:?}/{:?} actor {:?} stack {} -> {:?}",
                view.turn.ordinal,
                view.turn.phase,
                view.turn.step,
                position.actor(),
                view.stack.len(),
                actions.actions[0].kind
            );
        }
        let advanced = if passing {
            position.advance_pass(remaining)?
        } else {
            position.advance_owned(&actions.actions[0], remaining)?
        };
        match advanced {
            SimulationTransition::Complete {
                position: next,
                work_used,
                horizon_cost: next_cost,
            } => {
                used = used
                    .checked_add(work_used)
                    .ok_or(SimulationError::WorkBudget)?;
                position = next;
                horizon_cost = horizon_cost.max(next_cost.units());
            }
            // A forced step production refuses leaves the line unplayable
            // from here, which the caller reads as one edge gone.
            SimulationTransition::Illegal { work_used } => {
                used = used
                    .checked_add(work_used)
                    .ok_or(SimulationError::WorkBudget)?;
                return Ok(SearchTransition::Illegal { work_used: used });
            }
            SimulationTransition::WorkLimit { work_used } => {
                used = used
                    .checked_add(work_used)
                    .ok_or(SimulationError::WorkBudget)?;
                return Ok(SearchTransition::WorkLimit { work_used: used });
            }
        }
    }
    Ok(SearchTransition::WorkLimit { work_used: used })
}

/// Whether each forced continuation is printed, under `VIZIER_FORCED_TRACE`.
fn forced_trace() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("VIZIER_FORCED_TRACE").is_some())
}

/// Whether a forced pass is found from the offers alone, as it is unless
/// `VIZIER_FORCED_VIEW` measures with a full view.
fn forced_pass_fast() -> bool {
    static FAST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FAST.get_or_init(|| std::env::var_os("VIZIER_FORCED_VIEW").is_none())
}

/// Whether each pass found from the offers is checked against the full
/// legal actions, as tests always do, under `VIZIER_VERIFY_FORCED`.
/// Passes every priority window from `position` until `settled` says the
/// exchange under way is over, something other than priority is asked, or
/// the game ends. Past a horizon nothing is announced, so a priority window
/// has one continuation there, and a search need not stop at each: the
/// passes are one edge. `VIZIER_VERIFY_FORCED` checks every window's other
/// actions are announcements.
///
/// # Errors
/// As [`HypotheticalPosition::advance_pass`].
pub(super) fn pass_through(
    mut position: HypotheticalPosition,
    budget: u32,
    settled: impl Fn(&HypotheticalPosition) -> bool,
) -> Result<SearchTransition<HypotheticalPosition>, SimulationError> {
    let _span = crate::state::profile::span("pass_through");
    let mut used = 0_u32;
    for _ in 0..64 {
        if !position.priority_window_open() || settled(&position) {
            break;
        }
        if cfg!(test) || forced_pass_verified() {
            let actions = position.legal_actions(crate::MAX_SIMULATION_ACTIONS)?;
            assert!(
                actions.actions.iter().all(|action| matches!(
                    action.kind,
                    crate::SimulationActionKind::Pass
                        | crate::SimulationActionKind::Cast(_)
                        | crate::SimulationActionKind::ActivateAbility { .. }
                        | crate::SimulationActionKind::ActivateMana { .. }
                        | crate::SimulationActionKind::PlayLand(_)
                )) && actions
                    .actions
                    .iter()
                    .any(|action| action.kind == crate::SimulationActionKind::Pass),
                "a priority window offers more than a pass and announcements: {:?}",
                actions.actions
            );
        }
        let remaining = budget
            .checked_sub(used)
            .ok_or(SimulationError::WorkBudget)?;
        let advanced = position.advance_pass(remaining)?;
        let work_used = match &advanced {
            SimulationTransition::Complete { work_used, .. }
            | SimulationTransition::Illegal { work_used }
            | SimulationTransition::WorkLimit { work_used } => *work_used,
        };
        used = used
            .checked_add(work_used)
            .ok_or(SimulationError::WorkBudget)?;
        position = match advanced {
            SimulationTransition::Complete { position, .. } => position,
            SimulationTransition::Illegal { .. } => {
                return Ok(SearchTransition::Illegal { work_used: used });
            }
            SimulationTransition::WorkLimit { .. } => {
                return Ok(SearchTransition::WorkLimit { work_used: used });
            }
        };
    }
    Ok(SearchTransition::Complete {
        position,
        work_used: used,
        horizon_cost: 0,
    })
}

fn forced_pass_verified() -> bool {
    static VERIFIED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFIED.get_or_init(|| std::env::var_os("VIZIER_VERIFY_FORCED").is_some())
}
