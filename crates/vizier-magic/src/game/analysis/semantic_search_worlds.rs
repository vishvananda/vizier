//! More worlds for a search that finished its first with budget to spare.
//!
//! A single sampled world is searched as if its hidden cards were known, so
//! a card it happened to deal decides the move: one world's Fireball made
//! every line a proven loss. Searching more worlds costs depth only where
//! the first world already spent the budget, and in a browser game most
//! decisions finish their depth cap in a fraction of the deadline. So the
//! first world is searched as before, and while the slowest world so far
//! would still fit in what remains, another world is dealt and searched to
//! the same depth. Root values are added across worlds as chances to win
//! ([`SearchScore::calibrated`]), so no single world's dealt card decides.
//!
//! A null world can stand beside them: the first world's own deal, with the
//! opponent casting nothing from hand -- dealt or drawn, the cards are no
//! use to them; lands are still played. It is the hypothesis that the
//! opponent holds nothing that matters, weighed at a share the caller sets,
//! the sampled worlds standing for the rest, so a move that loses only when
//! the opponent holds a spell is not scored as though they surely do.

use std::cell::Cell;

use super::search::{SemanticSearchRequest, built, dealt, world_seed};
use crate::bot_search::{
    BeliefActionValue, BeliefSearchReport, SearchError, SearchEvaluator, SearchLimits, SearchScore,
};
use crate::game::analysis::SimulationDecision;
use crate::{CardPack, SimulationError, SimulationEvaluationObservation};

thread_local! {
    static WORLDS: Cell<Option<usize>> = const { Cell::new(None) };
    static NULL_WORLD: Cell<Option<f64>> = const { Cell::new(None) };
}

/// Sets how many worlds this thread's searches may widen to: `Some` as
/// said, `None` the default. A harness comparing two seats sets it for each.
pub fn set_adaptive_worlds(worlds: Option<usize>) {
    WORLDS.set(worlds);
}

/// The most worlds a search widens to: as this thread was told, or
/// `VIZIER_ADAPTIVE_WORLDS`, or one, which is no widening.
fn adaptive_worlds() -> usize {
    static DEFAULT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    WORLDS.get().unwrap_or_else(|| {
        *DEFAULT.get_or_init(|| {
            std::env::var("VIZIER_ADAPTIVE_WORLDS")
                .ok()
                .and_then(|worlds| worlds.parse().ok())
                .unwrap_or(1)
        })
    })
}

/// A null world's share when `VIZIER_NULL_WORLD` asks for one without
/// naming it.
const NULL_SHARE: f64 = 0.2;
/// The index a null world's root is numbered by, clear of sampled worlds'.
const NULL_INDEX: usize = 1 << 20;

/// Sets the share a null world takes in this thread's searches: `Some(0.0)`
/// for none, `None` the default. A harness comparing two seats sets it for
/// each.
pub fn set_null_world(share: Option<f64>) {
    NULL_WORLD.set(share);
}

/// The share a null world takes: as this thread was told, or as
/// `VIZIER_NULL_WORLD` says (a share, or [`NULL_SHARE`] when it names none),
/// or none.
fn null_share() -> f64 {
    static DEFAULT: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    NULL_WORLD
        .get()
        .unwrap_or_else(|| {
            *DEFAULT.get_or_init(|| {
                std::env::var("VIZIER_NULL_WORLD")
                    .ok()
                    .map_or(0.0, |share| share.parse().unwrap_or(NULL_SHARE))
            })
        })
        .clamp(0.0, 1.0)
}

/// Widens `report`, the search of `request`'s first world begun at
/// `started` on the deadline's clock, to more worlds while the budget
/// allows -- a null world first when one is asked for, then sampled
/// worlds up to the adaptive cap -- and chooses again from the values added
/// across them. A world whose search is interrupted is left out whole.
///
/// # Errors
/// As the search of a world.
pub(super) fn widen<E>(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: SearchLimits,
    evaluator: &E,
    report: &mut BeliefSearchReport<SimulationDecision>,
    started: Option<u64>,
) -> Result<(), SearchError<SimulationError>>
where
    E: SearchEvaluator<SimulationEvaluationObservation>,
{
    let cap = adaptive_worlds().min(super::MAX_SEMANTIC_SEARCH_WORLDS);
    let null = null_share();
    // A first world that finished on its own terms -- at the depth cap, or
    // earlier with every line decided -- leaves the rest of the budget.
    if (cap <= 1 && null <= 0.0)
        || request.worlds != 1
        || report.interrupted
        || report.candidates.len() < 2
    {
        return Ok(());
    }
    let clock = |deadline: crate::bot_search::Deadline| (deadline.now_ms)();
    let mut budget = Budget {
        slowest_ms: started
            .zip(limits.deadline)
            .map_or(0, |(started, deadline)| {
                clock(deadline).saturating_sub(started)
            }),
        slowest_nodes: report.stats.nodes,
        used_nodes: report.stats.nodes,
    };
    let mut sampled: Vec<BeliefActionValue<SimulationDecision>> = report
        .candidates
        .iter()
        .map(|candidate| calibrated(candidate.clone()))
        .collect();
    let mut sampled_worlds = 1_u32;
    let mut stratum: Option<(f64, Vec<BeliefActionValue<SimulationDecision>>)> = None;
    if null > 0.0 && budget.fits(limits) {
        let opponent = request
            .graph
            .players
            .iter()
            .map(|player| player.id)
            .find(|player| *player != request.graph.viewer);
        if let Some(opponent) = opponent {
            let seed = world_seed(request.seed, 0);
            let hypothesis = dealt(pack, request, seed).map_err(SearchError::Position)?;
            let position = built(
                pack,
                request,
                (NULL_INDEX, Some(opponent)),
                seed,
                &hypothesis,
            )
            .map_err(SearchError::Position)?;
            let next = budget.search(position, evaluator, request, limits, report)?;
            if !next.interrupted {
                report.completed_depth = report.completed_depth.min(next.completed_depth);
                stratum = Some((null, next.candidates.into_iter().map(calibrated).collect()));
            }
        }
    }
    for index in 1..cap {
        if !budget.fits(limits) {
            break;
        }
        let seed = world_seed(request.seed, index);
        let hypothesis = dealt(pack, request, seed).map_err(SearchError::Position)?;
        let position = built(pack, request, (index, None), seed, &hypothesis)
            .map_err(SearchError::Position)?;
        let next = budget.search(position, evaluator, request, limits, report)?;
        if next.interrupted {
            break;
        }
        report.completed_depth = report.completed_depth.min(next.completed_depth);
        merge(&mut sampled, next.candidates.into_iter().map(calibrated));
        sampled_worlds += 1;
    }
    let worlds = sampled_worlds + u32::from(stratum.is_some());
    if worlds == 1 {
        return Ok(());
    }
    // Each move's value: the null world's at its likelihood, the sampled
    // worlds' mean at the rest.
    let (share, null_values) = stratum.unwrap_or((0.0, Vec::new()));
    let mut combined = Vec::new();
    for candidate in sampled {
        let null_value = null_values
            .iter()
            .find(|value| value.action == candidate.action);
        if share > 0.0 && null_value.is_none() {
            continue;
        }
        // Sums of a few calibrated scores, far inside f64's exact integers.
        #[expect(clippy::cast_precision_loss, reason = "small sums")]
        let mean = candidate.score_sum as f64 / f64::from(sampled_worlds);
        #[expect(clippy::cast_precision_loss, reason = "small sums")]
        let value = null_value.map_or(mean, |null_value| {
            share * null_value.score_sum as f64 + (1.0 - share) * mean
        });
        let (worst, best, proven) = null_value.map_or(
            (candidate.worst, candidate.best, candidate.proven),
            |null_value| {
                (
                    candidate.worst.min(null_value.worst),
                    candidate.best.max(null_value.best),
                    candidate.proven && null_value.proven,
                )
            },
        );
        combined.push((
            value,
            BeliefActionValue {
                action: candidate.action,
                #[expect(clippy::cast_possible_truncation, reason = "a mean of scores")]
                score_sum: (value * f64::from(worlds)).round() as i64,
                worst,
                best,
                proven,
            },
        ));
    }
    let Some(top) = combined.iter().map(|(value, _)| *value).reduce(f64::max) else {
        return Ok(());
    };
    // The first world's choice stands among equals: it was chosen with the
    // tiebreakers a lone world has.
    let first = report.action.clone();
    report.action = combined
        .iter()
        .find(|(value, candidate)| *value >= top && Some(&candidate.action) == first.as_ref())
        .or_else(|| combined.iter().find(|(value, _)| *value >= top))
        .map(|(_, candidate)| candidate.action.clone());
    report.candidates = combined
        .into_iter()
        .map(|(_, candidate)| candidate)
        .collect();
    report.samples = usize::try_from(worlds).unwrap_or(usize::MAX);
    Ok(())
}

/// What widening has spent, and whether another world as slow as the
/// slowest so far still fits.
struct Budget {
    slowest_ms: u64,
    slowest_nodes: u64,
    used_nodes: u64,
}

impl Budget {
    fn fits(&self, limits: SearchLimits) -> bool {
        self.used_nodes.saturating_add(self.slowest_nodes) <= limits.max_nodes
            && limits.deadline.is_none_or(|deadline| {
                (deadline.now_ms)().saturating_add(self.slowest_ms) <= deadline.end_ms
            })
    }

    /// Searches one more world within what remains, charging it.
    fn search<E>(
        &mut self,
        position: crate::bot_search::ObjectivePosition,
        evaluator: &E,
        request: &SemanticSearchRequest<'_>,
        limits: SearchLimits,
        report: &mut BeliefSearchReport<SimulationDecision>,
    ) -> Result<BeliefSearchReport<SimulationDecision>, SearchError<SimulationError>>
    where
        E: SearchEvaluator<SimulationEvaluationObservation>,
    {
        let began = limits.deadline.map(|deadline| (deadline.now_ms)());
        let next = crate::bot_search::belief_minimax(
            &[position],
            evaluator,
            request.graph.viewer,
            SearchLimits {
                max_nodes: limits.max_nodes - self.used_nodes,
                ..limits
            },
        )?;
        self.used_nodes = self.used_nodes.saturating_add(next.stats.nodes);
        self.slowest_nodes = self.slowest_nodes.max(next.stats.nodes);
        if let (Some(began), Some(deadline)) = (began, limits.deadline) {
            self.slowest_ms = self
                .slowest_ms
                .max((deadline.now_ms)().saturating_sub(began));
        }
        add_stats(&mut report.stats, &next.stats);
        Ok(next)
    }
}

/// Adds `more`'s values to `into`'s, keeping only moves both have.
fn merge(
    into: &mut Vec<BeliefActionValue<SimulationDecision>>,
    more: impl Iterator<Item = BeliefActionValue<SimulationDecision>>,
) {
    let more: Vec<_> = more.collect();
    into.retain_mut(|candidate| {
        let Some(other) = more.iter().find(|other| other.action == candidate.action) else {
            return false;
        };
        candidate.score_sum += other.score_sum;
        candidate.worst = candidate.worst.min(other.worst);
        candidate.best = candidate.best.max(other.best);
        candidate.proven &= other.proven;
        true
    });
}

/// A lone world's root value on the scale values are added across worlds.
fn calibrated(
    candidate: BeliefActionValue<SimulationDecision>,
) -> BeliefActionValue<SimulationDecision> {
    let score =
        |value: i64| SearchScore::from_value(i32::try_from(value).unwrap_or(0)).calibrated();
    BeliefActionValue {
        score_sum: i64::from(score(candidate.score_sum).value()),
        worst: candidate.worst.calibrated(),
        best: candidate.best.calibrated(),
        ..candidate
    }
}

fn add_stats(total: &mut crate::bot_search::SearchStats, more: &crate::bot_search::SearchStats) {
    total.nodes += more.nodes;
    total.transitions += more.transitions;
    total.evaluations += more.evaluations;
    total.rules_work += more.rules_work;
    total.cache_hits += more.cache_hits;
    total.cutoffs += more.cutoffs;
    total.planning_steps += more.planning_steps;
    total.cycle_exclusions += more.cycle_exclusions;
}
