//! Bounded search envelopes, independent from the authoritative command ABI.

use prost::Message;
use vizier_magic::bot_search::{
    BeliefActionValue, BeliefSearchReport, SearchLimits, SearchScore, SearchStats,
};
use vizier_magic::{
    SimulationAction, SimulationDecision, SimulationDecklist, SimulationObservation,
};
use vizier_protocol::vizier::analysis::v8 as wire;

use super::{WireError, WireErrorKind, analysis_action, analysis_simulation};

#[derive(Debug, Clone)]
pub struct SimulationSearchRequest {
    pub root_epoch: u64,
    pub declared_decks: Vec<SimulationDecklist>,
    pub independent_seed: [u8; 32],
    pub samples: u32,
    pub limits: SearchLimits,
}

#[must_use]
pub fn encode_simulation_search_request(value: &SimulationSearchRequest) -> Vec<u8> {
    wire::SearchRequest {
        schema_version: SimulationObservation::SCHEMA_VERSION,
        root_epoch: value.root_epoch,
        declared_decks: value
            .declared_decks
            .iter()
            .map(super::analysis_decks::encode)
            .collect(),
        independent_seed: value.independent_seed.to_vec(),
        samples: value.samples,
        limits: Some(encode_limits(value.limits)),
    }
    .encode_to_vec()
}

pub(super) fn encode_limits(limits: SearchLimits) -> wire::SearchLimits {
    wire::SearchLimits {
        max_depth: u32::from(limits.max_depth),
        max_nodes: limits.max_nodes,
        max_rules_work: limits.max_rules_work,
        work_per_transition: limits.work_per_transition,
        actions_per_node: u32::try_from(limits.actions_per_node).unwrap_or(u32::MAX),
        table_entries: u32::try_from(limits.table_entries).unwrap_or(u32::MAX),
    }
}

pub(super) fn decode_limits(limits: wire::SearchLimits) -> Result<SearchLimits, WireError> {
    Ok(SearchLimits {
        max_depth: u16::try_from(limits.max_depth)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        max_nodes: limits.max_nodes,
        max_rules_work: limits.max_rules_work,
        work_per_transition: limits.work_per_transition,
        actions_per_node: usize::try_from(limits.actions_per_node)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        table_entries: usize::try_from(limits.table_entries)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        // A deadline is the host's to set on its own clock, never wired.
        deadline: None,
    })
}

/// # Errors
/// Rejects malformed envelopes, oversized collections, versions and seed sizes.
/// Execution/resource policy is enforced by the independent kernel before use.
pub fn decode_simulation_search_request(
    bytes: &[u8],
) -> Result<SimulationSearchRequest, WireError> {
    analysis_simulation::check_size(bytes)?;
    let value =
        wire::SearchRequest::decode(bytes).map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    analysis_simulation::check_version(value.schema_version)?;
    check_epoch(value.root_epoch)?;
    if value.declared_decks.len() != 2
        || value
            .declared_decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > vizier_magic::MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    let limits = value.limits.ok_or(error(WireErrorKind::MissingField))?;
    Ok(SimulationSearchRequest {
        root_epoch: value.root_epoch,
        declared_decks: value
            .declared_decks
            .into_iter()
            .map(super::analysis_decks::decode)
            .collect(),
        independent_seed: value
            .independent_seed
            .try_into()
            .map_err(|_| error(WireErrorKind::InvalidHash))?,
        samples: value.samples,
        limits: decode_limits(limits)?,
    })
}

#[must_use]
pub fn encode_simulation_search_response(
    epoch: u64,
    report: &BeliefSearchReport<SimulationAction>,
) -> Vec<u8> {
    wire::SearchResponse {
        schema_version: SimulationObservation::SCHEMA_VERSION,
        root_epoch: epoch,
        action: report.action.as_ref().map(analysis_action::encode),
        candidates: report
            .candidates
            .iter()
            .map(|candidate| wire::ActionValue {
                action: Some(analysis_action::encode(&candidate.action)),
                plan: None,
                score_sum: candidate.score_sum,
                worst: candidate.worst.value(),
                best: candidate.best.value(),
                proven: candidate.proven,
            })
            .collect(),
        completed_depth: u32::from(report.completed_depth),
        samples: u32::try_from(report.samples).unwrap_or(u32::MAX),
        interrupted: report.interrupted,
        truncated_actions: report.truncated_actions,
        no_progress: report.no_progress,
        excluded_actions: report
            .excluded_actions
            .iter()
            .map(analysis_action::encode)
            .collect(),
        plan: None,
        excluded_plans: Vec::new(),
        static_plan: None,
        stats: Some(wire::SearchStats {
            nodes: report.stats.nodes,
            transitions: report.stats.transitions,
            evaluations: report.stats.evaluations,
            rules_work: report.stats.rules_work,
            cache_hits: report.stats.cache_hits,
            cutoffs: report.stats.cutoffs,
            planning_steps: report.stats.planning_steps,
            cycle_exclusions: report.stats.cycle_exclusions,
        }),
    }
    .encode_to_vec()
}

/// # Errors
/// Rejects malformed results and inconsistent score/count envelopes. A decoded
/// action still requires the trusted live host's current-root validation.
pub fn decode_simulation_search_response(
    bytes: &[u8],
) -> Result<(u64, BeliefSearchReport<SimulationAction>), WireError> {
    analysis_simulation::check_size(bytes)?;
    let value =
        wire::SearchResponse::decode(bytes).map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    analysis_simulation::check_version(value.schema_version)?;
    check_epoch(value.root_epoch)?;
    if !(1..=32).contains(&value.samples)
        || value.candidates.len() + value.excluded_actions.len()
            > vizier_magic::MAX_SIMULATION_ACTIONS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    let stats = value.stats.ok_or(error(WireErrorKind::MissingField))?;
    let report = BeliefSearchReport {
        action: value.action.map(analysis_action::decode).transpose()?,
        candidates: value
            .candidates
            .into_iter()
            .map(|candidate| {
                let worst = score(candidate.worst)?;
                let best = score(candidate.best)?;
                if worst > best
                    || candidate.score_sum < i64::from(worst.value()) * i64::from(value.samples)
                    || candidate.score_sum > i64::from(best.value()) * i64::from(value.samples)
                {
                    return Err(error(WireErrorKind::InvalidId));
                }
                Ok(BeliefActionValue {
                    action: analysis_action::decode(
                        candidate.action.ok_or(error(WireErrorKind::MissingField))?,
                    )?,
                    score_sum: candidate.score_sum,
                    worst,
                    best,
                    proven: candidate.proven,
                })
            })
            .collect::<Result<_, WireError>>()?,
        completed_depth: u16::try_from(value.completed_depth)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        samples: usize::try_from(value.samples)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        interrupted: value.interrupted,
        truncated_actions: value.truncated_actions,
        no_progress: value.no_progress,
        excluded_actions: value
            .excluded_actions
            .into_iter()
            .map(analysis_action::decode)
            .collect::<Result<_, _>>()?,
        // A local fallback, not part of the search response.
        static_action: None,
        stats: SearchStats {
            nodes: stats.nodes,
            transitions: stats.transitions,
            evaluations: stats.evaluations,
            rules_work: stats.rules_work,
            cache_hits: stats.cache_hits,
            cutoffs: stats.cutoffs,
            planning_steps: stats.planning_steps,
            cycle_exclusions: stats.cycle_exclusions,
        },
    };
    validate_result(&report)?;
    Ok((value.root_epoch, report))
}

fn validate_result<A: Ord>(report: &BeliefSearchReport<A>) -> Result<(), WireError> {
    let invalid = if report.no_progress {
        report.action.is_some()
            || !report.candidates.is_empty()
            || report.completed_depth != 0
            || report.interrupted
            || report.excluded_actions.is_empty()
    } else {
        (report.action.is_none() && !(report.interrupted && report.completed_depth == 0))
            || (report.completed_depth == 0) != report.candidates.is_empty()
            || (report.completed_depth == 0 && !report.excluded_actions.is_empty())
            || (!report.candidates.is_empty()
                && !report
                    .candidates
                    .iter()
                    .any(|candidate| Some(&candidate.action) == report.action.as_ref()))
    };
    let mut actions = std::collections::BTreeSet::new();
    if invalid
        || (report.static_action.is_some()
            && (report.action.is_some()
                || !report.interrupted
                || report.completed_depth != 0
                || report.no_progress))
        || report
            .candidates
            .iter()
            .map(|candidate| &candidate.action)
            .chain(report.excluded_actions.iter())
            .any(|action| !actions.insert(action))
    {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(())
}

/// Encodes a search over complete decisions. Each decision's first step
/// fills the single-action fields for readers of earlier builds; the whole
/// plan travels beside it.
#[must_use]
pub fn encode_decision_search_response(
    epoch: u64,
    report: &BeliefSearchReport<SimulationDecision>,
) -> Vec<u8> {
    let steps = |decision: &SimulationDecision| wire::DecisionSteps {
        steps: decision.steps.iter().map(analysis_action::encode).collect(),
    };
    let first = |decision: &SimulationDecision| decision.steps.first().map(analysis_action::encode);
    wire::SearchResponse {
        schema_version: SimulationObservation::SCHEMA_VERSION,
        root_epoch: epoch,
        action: report.action.as_ref().and_then(first),
        plan: report.action.as_ref().map(steps),
        candidates: report
            .candidates
            .iter()
            .map(|candidate| wire::ActionValue {
                action: first(&candidate.action),
                plan: Some(steps(&candidate.action)),
                score_sum: candidate.score_sum,
                worst: candidate.worst.value(),
                best: candidate.best.value(),
                proven: candidate.proven,
            })
            .collect(),
        completed_depth: u32::from(report.completed_depth),
        samples: u32::try_from(report.samples).unwrap_or(u32::MAX),
        interrupted: report.interrupted,
        truncated_actions: report.truncated_actions,
        no_progress: report.no_progress,
        excluded_actions: report.excluded_actions.iter().filter_map(first).collect(),
        excluded_plans: report.excluded_actions.iter().map(steps).collect(),
        static_plan: report.static_action.as_ref().map(steps),
        stats: Some(encode_stats(&report.stats)),
    }
    .encode_to_vec()
}

/// # Errors
/// Rejects malformed results and inconsistent score/count envelopes, and a
/// plan without steps or with more than `MAX_DECISION_STEPS`.
pub fn decode_decision_search_response(
    bytes: &[u8],
) -> Result<(u64, BeliefSearchReport<SimulationDecision>), WireError> {
    analysis_simulation::check_size(bytes)?;
    let value =
        wire::SearchResponse::decode(bytes).map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    analysis_simulation::check_version(value.schema_version)?;
    check_epoch(value.root_epoch)?;
    if !(1..=32).contains(&value.samples)
        || value.candidates.len() + value.excluded_plans.len()
            > vizier_magic::MAX_SIMULATION_ACTIONS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    let stats = value.stats.ok_or(error(WireErrorKind::MissingField))?;
    let decision = |plan: Option<wire::DecisionSteps>, action: Option<wire::SimulationAction>| {
        let steps = match plan {
            Some(plan) => plan.steps,
            None => action.into_iter().collect(),
        };
        if steps.is_empty() || steps.len() > vizier_magic::MAX_DECISION_STEPS {
            return Err(error(WireErrorKind::CollectionTooLarge));
        }
        Ok(SimulationDecision {
            steps: steps
                .into_iter()
                .map(analysis_action::decode)
                .collect::<Result<_, WireError>>()?,
        })
    };
    let samples = value.samples;
    let report = BeliefSearchReport {
        action: match (value.plan, value.action) {
            (None, None) => None,
            (plan, action) => Some(decision(plan, action)?),
        },
        candidates: value
            .candidates
            .into_iter()
            .map(|candidate| {
                let worst = score(candidate.worst)?;
                let best = score(candidate.best)?;
                if worst > best
                    || candidate.score_sum < i64::from(worst.value()) * i64::from(samples)
                    || candidate.score_sum > i64::from(best.value()) * i64::from(samples)
                {
                    return Err(error(WireErrorKind::InvalidId));
                }
                Ok(BeliefActionValue {
                    action: decision(candidate.plan, candidate.action)?,
                    score_sum: candidate.score_sum,
                    worst,
                    best,
                    proven: candidate.proven,
                })
            })
            .collect::<Result<_, WireError>>()?,
        completed_depth: u16::try_from(value.completed_depth)
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        samples: usize::try_from(samples).map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
        interrupted: value.interrupted,
        truncated_actions: value.truncated_actions,
        no_progress: value.no_progress,
        excluded_actions: value
            .excluded_plans
            .into_iter()
            .map(|plan| decision(Some(plan), None))
            .collect::<Result<_, _>>()?,
        static_action: value
            .static_plan
            .map(|plan| decision(Some(plan), None))
            .transpose()?,
        stats: decode_stats(&stats),
    };
    validate_result(&report)?;
    Ok((value.root_epoch, report))
}

fn encode_stats(stats: &SearchStats) -> wire::SearchStats {
    wire::SearchStats {
        nodes: stats.nodes,
        transitions: stats.transitions,
        evaluations: stats.evaluations,
        rules_work: stats.rules_work,
        cache_hits: stats.cache_hits,
        cutoffs: stats.cutoffs,
        planning_steps: stats.planning_steps,
        cycle_exclusions: stats.cycle_exclusions,
    }
}

fn decode_stats(stats: &wire::SearchStats) -> SearchStats {
    SearchStats {
        nodes: stats.nodes,
        transitions: stats.transitions,
        evaluations: stats.evaluations,
        rules_work: stats.rules_work,
        cache_hits: stats.cache_hits,
        cutoffs: stats.cutoffs,
        planning_steps: stats.planning_steps,
        cycle_exclusions: stats.cycle_exclusions,
    }
}

fn score(value: i32) -> Result<SearchScore, WireError> {
    if (SearchScore::LOSS.value()..=SearchScore::WIN.value()).contains(&value) {
        Ok(SearchScore::from_value(value))
    } else {
        Err(error(WireErrorKind::InvalidId))
    }
}

fn check_epoch(epoch: u64) -> Result<(), WireError> {
    if epoch == 0 {
        Err(error(WireErrorKind::InvalidId))
    } else {
        Ok(())
    }
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.search")
}

#[cfg(test)]
#[path = "analysis_search_tests.rs"]
mod tests;
