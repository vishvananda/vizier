//! Example-only counters. No search inputs, limits, ordering or keys change.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use vizier_core::{Hash256, PlayerId};
use vizier_magic::bot_search::{
    BeliefSearchReport, MaterialEvaluator, PrototypePolicyPosition, SearchActions, SearchError,
    SearchLimits, SearchPosition, SearchScore, SearchTransition, belief_minimax,
};
use vizier_magic::{
    SimulationAction, SimulationActionKind, SimulationError, SimulationEvaluationObservation,
    SimulationHorizonCompletion,
};

const MAX_TRACE_BUCKETS: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ActionKind {
    PlayLand,
    Cast,
    Attack,
    Block,
    Damage,
    SelectCards,
    PaySource,
    CommitPayment,
    CancelPayment,
    ActivateMana,
    ActivateAbility,
    ChooseTarget,
    CancelTarget,
    Pass,
    Keep,
    Mulligan,
    /// A prompt answer outside V8's admitted profiles.
    Prompt,
}

impl ActionKind {
    const fn of(action: &SimulationActionKind) -> Self {
        match action {
            SimulationActionKind::PlayLand(_) => Self::PlayLand,
            SimulationActionKind::Cast(_) => Self::Cast,
            SimulationActionKind::Attack { .. } => Self::Attack,
            SimulationActionKind::Block(_) => Self::Block,
            SimulationActionKind::Damage(_) => Self::Damage,
            SimulationActionKind::SelectCards(_) => Self::SelectCards,
            SimulationActionKind::PaySource { .. } => Self::PaySource,
            SimulationActionKind::CommitPayment => Self::CommitPayment,
            SimulationActionKind::CancelPayment => Self::CancelPayment,
            SimulationActionKind::ActivateMana { .. } => Self::ActivateMana,
            SimulationActionKind::ActivateAbility { .. } => Self::ActivateAbility,
            SimulationActionKind::ChooseTarget(_) => Self::ChooseTarget,
            SimulationActionKind::CancelTarget => Self::CancelTarget,
            SimulationActionKind::Pass => Self::Pass,
            SimulationActionKind::Keep => Self::Keep,
            SimulationActionKind::Mulligan => Self::Mulligan,
            _ => Self::Prompt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Completion {
    None,
    ReversiblePayment,
    StackResolution,
    CombatDamage,
    ScheduledEvent,
}

impl Completion {
    const fn of(value: Option<SimulationHorizonCompletion>) -> Self {
        match value {
            None => Self::None,
            Some(SimulationHorizonCompletion::ReversiblePayment) => Self::ReversiblePayment,
            Some(SimulationHorizonCompletion::StackResolution) => Self::StackResolution,
            Some(SimulationHorizonCompletion::CombatDamage) => Self::CombatDamage,
            Some(SimulationHorizonCompletion::ScheduledEvent) => Self::ScheduledEvent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Bucket {
    root_action: Rc<SimulationAction>,
    action_kind: ActionKind,
    parent_completion: Completion,
}

#[derive(Debug, Default, Clone)]
struct Counts {
    attempts: u64,
    completed: u64,
    work_limited: u64,
    /// Edges production refused after the enumeration offered them.
    illegal: u64,
    errors: u64,
    work_used: u64,
    zero_horizon: u64,
    horizon_units: u64,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct WorldTrace {
    buckets: BTreeMap<Bucket, Counts>,
    /// Counts beyond the bounded detailed key space remain visible here.
    overflow: Counts,
}

impl WorldTrace {
    fn counts(&mut self, key: Bucket) -> &mut Counts {
        if self.buckets.len() < MAX_TRACE_BUCKETS || self.buckets.contains_key(&key) {
            self.buckets.entry(key).or_default()
        } else {
            &mut self.overflow
        }
    }
}

struct Position<'a> {
    inner: Cow<'a, PrototypePolicyPosition>,
    counters: Rc<RefCell<WorldTrace>>,
    root_action: Option<Rc<SimulationAction>>,
}

pub(crate) fn search_with_trace(
    worlds: &[PrototypePolicyPosition],
    evaluator: &MaterialEvaluator,
    perspective: PlayerId,
    limits: SearchLimits,
) -> Result<(BeliefSearchReport<SimulationAction>, Vec<WorldTrace>), SearchError<SimulationError>> {
    let positions = worlds
        .iter()
        .map(|world| Position {
            inner: Cow::Borrowed(world),
            counters: Rc::new(RefCell::new(WorldTrace::default())),
            root_action: None,
        })
        .collect::<Vec<_>>();
    // Exactly one search. Roots borrow existing worlds; children retain the
    // underlying production fork's owned result, without extra engine clones.
    let report = belief_minimax(&positions, evaluator, perspective, limits)?;
    let traces = positions
        .iter()
        .map(|position| position.counters.borrow().clone())
        .collect();
    Ok((report, traces))
}

impl SearchPosition for Position<'_> {
    type Action = SimulationAction;
    type Observation = SimulationEvaluationObservation;
    type Error = SimulationError;

    fn actor(&self) -> PlayerId {
        self.inner.actor()
    }
    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore> {
        self.inner.terminal_score(perspective)
    }
    fn observe(&self, viewer: PlayerId) -> Self::Observation {
        self.inner.observe(viewer)
    }
    fn transposition_key(&self) -> Hash256 {
        self.inner.transposition_key()
    }
    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        self.inner.information_key(viewer)
    }
    fn planning_cycle_key(&self) -> Option<Hash256> {
        self.inner.planning_cycle_key()
    }
    fn requires_horizon_completion(&self) -> bool {
        self.inner.requires_horizon_completion()
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.inner.legal_actions(limit)
    }
    fn fork_after(
        &self,
        action: &Self::Action,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, Self::Error> {
        let root_action = self
            .root_action
            .clone()
            .unwrap_or_else(|| Rc::new(action.clone()));
        let bucket = Bucket {
            root_action: Rc::clone(&root_action),
            action_kind: ActionKind::of(&action.kind),
            parent_completion: Completion::of(self.inner.position().horizon_completion()),
        };
        let result = self.inner.fork_after(action, work_budget);
        let mut counters = self.counters.borrow_mut();
        let counts = counters.counts(bucket);
        counts.attempts += 1;
        match &result {
            Ok(SearchTransition::Complete {
                work_used,
                horizon_cost,
                ..
            }) => {
                counts.completed += 1;
                counts.work_used += u64::from(*work_used);
                counts.zero_horizon += u64::from(*horizon_cost == 0);
                counts.horizon_units += u64::from(*horizon_cost);
            }
            Ok(SearchTransition::WorkLimit { work_used }) => {
                counts.work_limited += 1;
                counts.work_used += u64::from(*work_used);
            }
            // An edge production refused. Not an error: the position is
            // still readable, it just has one fewer way out.
            Ok(SearchTransition::Illegal { work_used }) => {
                counts.illegal += 1;
                counts.work_used += u64::from(*work_used);
            }
            Err(_) => counts.errors += 1,
        }
        drop(counters);
        Ok(match result? {
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => SearchTransition::Complete {
                position: Self {
                    inner: Cow::Owned(position),
                    counters: Rc::clone(&self.counters),
                    root_action: Some(root_action),
                },
                work_used,
                horizon_cost,
            },
            SearchTransition::WorkLimit { work_used } => SearchTransition::WorkLimit { work_used },
            SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_magic::bot_search::sample_hypothesis;
    use vizier_magic::{CardPack, ObservedSimulationPosition, SimulationProfileId};

    #[test]
    fn trace_preserves_the_complete_search_report_and_accounts_for_forks() {
        let pack = CardPack::from_artifact(super::super::super::PACK).unwrap();
        let profile = SimulationProfileId::DeclaredPrintedCombatV1;
        let (live, decks) = super::super::super::setup(&pack, profile).unwrap();
        let root = super::super::super::current_root(&live, &decks, profile).unwrap();
        let observation = root.observation();
        let observed =
            ObservedSimulationPosition::import(pack.clone(), observation.clone()).unwrap();
        let worlds = (1..=2)
            .map(|id| {
                let hypothesis =
                    sample_hypothesis(&pack, observation, &decks, [17; 32], id).unwrap();
                PrototypePolicyPosition::new(observed.materialize(&hypothesis).unwrap())
            })
            .collect::<Vec<_>>();
        let limits = SearchLimits {
            max_depth: 1,
            max_nodes: 64,
            max_rules_work: 2560,
            ..SearchLimits::default()
        };
        let evaluator = MaterialEvaluator::new(pack);
        let plain = belief_minimax(&worlds, &evaluator, observation.viewer, limits).unwrap();
        let (traced, traces) =
            search_with_trace(&worlds, &evaluator, observation.viewer, limits).unwrap();
        assert_eq!(traced.action, plain.action);
        assert_eq!(traced.candidates, plain.candidates);
        assert_eq!(traced.completed_depth, plain.completed_depth);
        assert_eq!(traced.samples, plain.samples);
        assert_eq!(traced.interrupted, plain.interrupted);
        assert_eq!(traced.truncated_actions, plain.truncated_actions);
        assert_eq!(traced.no_progress, plain.no_progress);
        assert_eq!(traced.excluded_actions, plain.excluded_actions);
        assert_eq!(traced.stats, plain.stats);
        assert_eq!(traces.len(), 2);
        let attempts = traces
            .iter()
            .flat_map(|trace| trace.buckets.values())
            .map(|counts| counts.attempts)
            .sum::<u64>();
        assert_eq!(attempts, traced.stats.transitions);
    }
}
