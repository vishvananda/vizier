//! Equal-sample root action comparison, with synchronized completed horizons.
//!
//! Reversible planning uses one shared continuation across the sampled worlds.
//! After committed progress, future decisions see a completed hypothetical
//! world. This does not solve general strategy fusion or imperfect-information
//! equilibrium beyond the current reversible transaction.

use vizier_core::PlayerId;

use super::minimax::{Runner, Traversal, actions, validate_limits};
use super::{
    SearchActions, SearchError, SearchEvaluator, SearchLimits, SearchPosition, SearchScore,
    SearchStats, SearchTransition,
};

struct RootComparison<A> {
    candidates: Vec<BeliefActionValue<A>>,
    excluded_actions: Vec<A>,
    interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeliefActionValue<A> {
    pub action: A,
    /// Exact numerator; divide by the report's sample count for the mean.
    pub score_sum: i64,
    pub worst: SearchScore,
    pub best: SearchScore,
    /// Every world's value is the exact outcome of a subtree of terminal
    /// leaves, which deeper search cannot change.
    pub proven: bool,
}

pub struct BeliefSearchReport<A> {
    pub action: Option<A>,
    /// Every returned candidate completes the same horizon in every world.
    /// An interrupted first horizon may return a subset, explicitly truncated.
    pub candidates: Vec<BeliefActionValue<A>>,
    pub completed_depth: u16,
    pub samples: usize,
    pub interrupted: bool,
    pub truncated_actions: bool,
    pub no_progress: bool,
    /// Actions with no common noncyclic planning continuation across worlds.
    /// These are excluded by the experiment policy, not illegal game actions.
    pub excluded_actions: Vec<A>,
    /// When no candidate completed the first horizon, a search over whole
    /// decisions offers the one whose own step scores best by one static
    /// evaluation, summed over the worlds ([`static_belief_choice`]). It is
    /// not a search value and is played only if the caller chooses; the
    /// first enumerated decision is otherwise the empty attack or block
    /// wherever combat is on offer.
    pub static_action: Option<A>,
    pub stats: SearchStats,
}

/// Compares each present action over 1..=32 equally weighted independent worlds.
/// Every world must have the same root actor, permitted information and legal
/// root actions. Limits apply per world, cumulatively over iterative deepening.
/// Zero-horizon continuations retain common action/information mappings and a
/// shared choice until committed progress; later decisions remain determinized.
/// A partial sample set never contributes a score. If the first horizon cannot
/// finish all actions, each root receives a share of the remaining budget;
/// completed candidates from all worlds remain useful as
/// an explicitly truncated comparison. Deeper interruption retains the prior
/// completed comparison instead of mixing horizons.
///
/// # Errors
/// Rejects inconsistent root information/action mappings and adapter failures.
pub fn belief_minimax<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    limits_per_world: SearchLimits,
) -> Result<BeliefSearchReport<P::Action>, SearchError<P::Error>> {
    if super::mcts::mcts_selected() && !super::mcts::mcts_steps_selected() {
        return super::mcts::belief_mcts(worlds, evaluator, perspective, limits_per_world);
    }
    belief_minimax_after(worlds, &[], evaluator, perspective, limits_per_world)
}

/// As [`belief_minimax`], for roots reached through earlier positions. Each
/// world's `histories` entry lists the planning-cycle keys of the positions
/// its root was reached through, such as a stable decision and announcement
/// steps replayed since; returning to one is a cycle, not progress. An empty
/// slice gives no history to any world.
///
/// # Errors
/// As [`belief_minimax`], and rejects histories for another number of worlds.
pub fn belief_minimax_after<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    histories: &[Vec<vizier_core::Hash256>],
    evaluator: &E,
    perspective: PlayerId,
    limits_per_world: SearchLimits,
) -> Result<BeliefSearchReport<P::Action>, SearchError<P::Error>> {
    validate_limits(limits_per_world)?;
    crate::search_profile::begin_search();
    if !(1..=32).contains(&worlds.len())
        || (!histories.is_empty() && histories.len() != worlds.len())
    {
        return Err(SearchError::InvalidWorldCount);
    }
    let available = common_actions(worlds, perspective, limits_per_world)?;
    let root_actions = available.actions;
    let mut report = BeliefSearchReport {
        action: None,
        candidates: Vec::new(),
        completed_depth: 0,
        samples: worlds.len(),
        interrupted: false,
        truncated_actions: !available.complete,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats: SearchStats::default(),
    };
    let mut runners: Vec<Runner<'_, P, E>> = worlds
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let mut runner = Runner::new(evaluator, perspective, limits_per_world);
            if let Some(history) = histories.get(index) {
                runner.remember(history);
            }
            runner
        })
        .collect();
    for depth in 1..=limits_per_world.max_depth {
        let horizon = compare_actions(worlds, &mut runners, &root_actions, depth)?;
        if horizon.interrupted {
            report.interrupted = true;
            if report.completed_depth > 0 || horizon.candidates.is_empty() {
                break;
            }
            report.truncated_actions = true;
        }
        let candidates = horizon.candidates;
        if candidates.is_empty() {
            if !available.enumeration_complete {
                report.interrupted = true;
                break;
            }
            report.action = None;
            report.candidates.clear();
            report.completed_depth = 0;
            report.no_progress = true;
            report.excluded_actions = horizon.excluded_actions;
            break;
        }
        report.action = choose(
            worlds,
            evaluator,
            perspective,
            limits_per_world.work_per_transition,
            &candidates,
        )
        .map(|candidate| candidate.action.clone());
        report.candidates = candidates;
        report.completed_depth = depth;
        report.excluded_actions = horizon.excluded_actions;
        if report.interrupted || decided(&report.candidates) {
            break;
        }
    }
    for runner in &runners {
        report.truncated_actions |= runner.truncated;
        add_stats(&mut report.stats, runner.stats);
    }
    Ok(report)
}

/// The action whose own step leaves the perspective best off by one static
/// evaluation summed over the worlds, for a search that completed none. The
/// caller vouches that every action is a whole decision whose result can be
/// read: this reads it however much is left to resolve, as a search leaf
/// would not. An action that does not replay in some world within one
/// transition's work is passed over; ties go to the first in order, as the
/// search breaks them.
#[must_use]
pub fn static_belief_choice<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    work_budget: u32,
    actions: &[P::Action],
) -> Option<P::Action> {
    let value = |action: &P::Action| {
        worlds
            .iter()
            .map(|world| match world.fork_after(action, work_budget).ok()? {
                SearchTransition::Complete { position, .. } => Some(i64::from(
                    position
                        .terminal_score(perspective)
                        .unwrap_or_else(|| {
                            evaluator.evaluate(&position.observe(perspective), perspective)
                        })
                        .value(),
                )),
                SearchTransition::WorkLimit { .. } | SearchTransition::Illegal { .. } => None,
            })
            .sum::<Option<i64>>()
    };
    let mut best: Option<(i64, &P::Action)> = None;
    for action in actions {
        if let Some(score) = value(action)
            && best.is_none_or(|(held, _)| score > held)
        {
            best = Some((score, action));
        }
    }
    best.map(|(_, action)| action.clone())
}

/// The candidate to play: the best at the horizon, and among candidates the
/// horizon cannot tell apart, the one whose own step leaves the actor best
/// off now. The search read them as coming to the same thing, so what each
/// spends before that decides: a land tapped for nothing loses to passing,
/// and a step that keeps a card in hand to one that spends it for the same
/// result. A step that costs no horizon, planning or a pass that only hands
/// priority over, has neither spent nor gained yet, and is read as the
/// position it starts from; a step that does not replay within the work of
/// one transition goes behind those that do; ties that remain go to the
/// first in order. A root still completing its own planning has no board
/// to read, and keeps its first candidate.
fn choose<'c, P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    work_budget: u32,
    candidates: &'c [BeliefActionValue<P::Action>],
) -> Option<&'c BeliefActionValue<P::Action>> {
    let top = candidates
        .iter()
        .map(|candidate| candidate.score_sum)
        .max()?;
    // Passing can advance to a draw/main phase while an activation's immediate
    // snapshot still precedes it. Comparing those unequal moments rewarded
    // pointless Ley Druid activations. At an equal completed horizon, preserve
    // the option to act later before applying the immediate-value tiebreaker.
    let commitment = |candidate: &BeliefActionValue<P::Action>| {
        worlds
            .iter()
            .map(|world| u32::from(world.action_commitment(&candidate.action)))
            .sum::<u32>()
    };
    let least_commitment = candidates
        .iter()
        .filter(|candidate| candidate.score_sum == top)
        .map(commitment)
        .min()?;
    let mut tied = candidates.iter().filter(|candidate| {
        candidate.score_sum == top && commitment(candidate) == least_commitment
    });
    let first = tied.next()?;
    if tied.next().is_none()
        || worlds
            .iter()
            .any(SearchPosition::requires_horizon_completion)
    {
        return Some(first);
    }
    let value = |position: &P| {
        i64::from(
            position
                .terminal_score(perspective)
                .unwrap_or_else(|| evaluator.evaluate(&position.observe(perspective), perspective))
                .value(),
        )
    };
    let immediate = |candidate: &BeliefActionValue<P::Action>| {
        worlds
            .iter()
            .map(
                |world| match world.fork_after(&candidate.action, work_budget).ok()? {
                    SearchTransition::Complete {
                        position,
                        horizon_cost,
                        ..
                    } => Some(if horizon_cost == 0 {
                        value(world)
                    } else {
                        value(&position)
                    }),
                    SearchTransition::WorkLimit { .. } | SearchTransition::Illegal { .. } => None,
                },
            )
            .sum::<Option<i64>>()
    };
    let mut best = (first, immediate(first));
    for candidate in candidates
        .iter()
        .filter(|candidate| candidate.score_sum == top && commitment(candidate) == least_commitment)
        .skip(1)
    {
        let value = immediate(candidate);
        if value > best.1 {
            best = (candidate, value);
        }
    }
    Some(best.0)
}

/// Whether the root is settled at this horizon: some candidate provably wins
/// in every world, or every candidate provably loses in every world.
fn decided<A>(candidates: &[BeliefActionValue<A>]) -> bool {
    candidates
        .iter()
        .any(|candidate| candidate.proven && candidate.worst.is_win())
        || candidates
            .iter()
            .all(|candidate| candidate.proven && candidate.best.is_loss())
}

pub(super) fn common_actions<P: SearchPosition>(
    worlds: &[P],
    perspective: PlayerId,
    limits: SearchLimits,
) -> Result<SearchActions<P::Action>, SearchError<P::Error>> {
    if worlds[0].actor() != perspective || worlds[0].terminal_score(perspective).is_some() {
        return Err(SearchError::InformationMismatch);
    }
    let initial = actions(&worlds[0], limits.actions_per_node)?;
    if worlds.len() == 1 {
        return Ok(initial);
    }
    let key = worlds[0].information_key(perspective);
    let mut complete = initial.complete;
    let mut enumeration_complete = initial.enumeration_complete;
    for world in &worlds[1..] {
        if world.actor() != perspective
            || world.terminal_score(perspective).is_some()
            || world.information_key(perspective) != key
        {
            return Err(SearchError::InformationMismatch);
        }
        let available = actions(world, limits.actions_per_node)?;
        // Ordered equality also pins deterministic tie-breaking and any bounded
        // action prefix. Private-world ordering must not bias a root decision.
        if available.actions != initial.actions {
            return Err(SearchError::ActionSetMismatch);
        }
        complete &= available.complete;
        enumeration_complete &= available.enumeration_complete;
    }
    Ok(SearchActions {
        actions: initial.actions,
        complete,
        enumeration_complete,
    })
}

fn compare_actions<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    runners: &mut [Runner<'_, P, E>],
    actions: &[P::Action],
    depth: u16,
) -> Result<RootComparison<P::Action>, SearchError<P::Error>> {
    let mut values = Vec::with_capacity(actions.len());
    let mut excluded_actions = Vec::new();
    let mut interrupted = false;
    for (index, action) in actions.iter().enumerate() {
        let mut value = BeliefActionValue {
            action: action.clone(),
            score_sum: 0,
            worst: SearchScore::WIN,
            best: SearchScore::LOSS,
            proven: true,
        };
        // At the first horizon each root action may spend a share of what
        // remains, so no single action starves the rest; the share is at
        // least a quarter, since the actions come in the order the actor
        // would try them and a wide board offers dozens, of which the
        // first few are the ones that decide.
        let saved_limits: Vec<_> = if depth == 1 {
            runners
                .iter_mut()
                .map(|runner| runner.reserve_root_budget((actions.len() - index).min(4)))
                .collect()
        } else {
            Vec::new()
        };
        let result = super::joint_planning::action_value(worlds, runners, action, depth);
        for (runner, limits) in runners.iter_mut().zip(saved_limits) {
            runner.restore_root_budget(limits);
        }
        let scores = match result? {
            Traversal::Complete(scores) => scores,
            Traversal::NoProgress => {
                excluded_actions.push(action.clone());
                continue;
            }
            Traversal::Interrupted if depth == 1 => {
                interrupted = true;
                continue;
            }
            Traversal::Interrupted => {
                return Ok(RootComparison {
                    candidates: values,
                    excluded_actions,
                    interrupted: true,
                });
            }
        };
        for world in scores {
            value.score_sum += i64::from(world.score.value());
            value.worst = value.worst.min(world.score);
            value.best = value.best.max(world.score);
            value.proven &= world.proven;
        }
        values.push(value);
    }
    Ok(RootComparison {
        candidates: values,
        excluded_actions,
        interrupted,
    })
}

fn add_stats(total: &mut SearchStats, sample: SearchStats) {
    total.nodes += sample.nodes;
    total.transitions += sample.transitions;
    total.evaluations += sample.evaluations;
    total.rules_work += sample.rules_work;
    total.cache_hits += sample.cache_hits;
    total.cutoffs += sample.cutoffs;
    total.planning_steps += sample.planning_steps;
    total.cycle_exclusions += sample.cycle_exclusions;
}
