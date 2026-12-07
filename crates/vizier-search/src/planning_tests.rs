use std::sync::Arc;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use super::*;

#[path = "planning_coverage_tests.rs"]
mod coverage;

#[derive(Clone)]
struct Step {
    actor: PlayerId,
    value: i32,
    planning: bool,
    edges: Vec<(usize, u16)>,
}

#[derive(Clone)]
struct PlanningPosition {
    nodes: Arc<Vec<Step>>,
    current: usize,
}

struct Value;

impl SearchEvaluator<i32> for Value {
    fn evaluate(&self, value: &i32, _viewer: PlayerId) -> SearchScore {
        assert_ne!(
            *value, 999,
            "an unfinished payment must never be a scored leaf"
        );
        SearchScore::heuristic(*value)
    }
}

impl SearchPosition for PlanningPosition {
    type Action = usize;
    type Observation = i32;
    type Error = ();

    fn actor(&self) -> PlayerId {
        self.nodes[self.current].actor
    }
    fn terminal_score(&self, _viewer: PlayerId) -> Option<SearchScore> {
        let node = &self.nodes[self.current];
        node.edges
            .is_empty()
            .then(|| SearchScore::heuristic(node.value))
    }
    fn observe(&self, _viewer: PlayerId) -> i32 {
        self.nodes[self.current].value
    }
    fn transposition_key(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"planning-fixture-private");
        hash.u64(self.current as u64);
        hash.finish()
    }
    fn information_key(&self, _viewer: PlayerId) -> Hash256 {
        // Distinct private states can intentionally share one public view.
        Hash256([77; 32])
    }
    fn planning_cycle_key(&self) -> Option<Hash256> {
        (!self.requires_horizon_completion()).then(|| self.transposition_key())
    }
    fn requires_horizon_completion(&self) -> bool {
        self.nodes[self.current].planning
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<usize>, ()> {
        let edges = &self.nodes[self.current].edges;
        Ok(SearchActions {
            actions: edges.iter().take(limit).map(|(child, _)| *child).collect(),
            complete: edges.len() <= limit,
            enumeration_complete: edges.len() <= limit,
        })
    }
    fn fork_after(&self, action: &usize, budget: u32) -> Result<SearchTransition<Self>, ()> {
        let cost = self.nodes[self.current]
            .edges
            .iter()
            .find(|(child, _)| child == action)
            .ok_or(())?
            .1;
        if budget == 0 {
            return Ok(SearchTransition::WorkLimit { work_used: 0 });
        }
        Ok(SearchTransition::Complete {
            position: Self {
                current: *action,
                ..self.clone()
            },
            work_used: 1,
            horizon_cost: cost,
        })
    }
}

fn step(value: i32, planning: bool, edges: &[(usize, u16)]) -> Step {
    Step {
        actor: PlayerId(1),
        value,
        planning,
        edges: edges.to_vec(),
    }
}

fn graph(nodes: Vec<Step>) -> PlanningPosition {
    PlanningPosition {
        nodes: Arc::new(nodes),
        current: 0,
    }
}

fn limits() -> SearchLimits {
    SearchLimits {
        max_depth: 1,
        max_nodes: 1000,
        table_entries: 256,
        ..SearchLimits::default()
    }
}

fn payment(pass_value: i32) -> PlanningPosition {
    graph(vec![
        step(100, false, &[(1, 0), (3, 1)]),        // Cast, Pass.
        step(999, true, &[(2, 1), (4, 0), (0, 0)]), // Commit, stage, Cancel.
        step(50, false, &[]),
        step(pass_value, false, &[]),
        step(999, true, &[(2, 1), (0, 0)]), // Commit or cancel staged sources.
    ])
}

#[test]
fn planning_finishes_before_scoring_and_cannot_delay_the_horizon() {
    let root = payment(0);
    for depth in [1, 2, 3] {
        let config = SearchLimits {
            max_depth: depth,
            ..limits()
        };
        let report = minimax(&root, &Value, PlayerId(1), config).unwrap();
        assert_eq!(report.action, Some(1));
        assert_eq!(report.score.unwrap().value(), 50);
        assert_eq!(report.completed_depth, depth);
        assert!(!report.no_progress);
        assert!(report.stats.cycle_exclusions > 0);
        assert!(report.stats.planning_steps > 0);
        let ensemble =
            belief_minimax(&[root.clone(), root.clone()], &Value, PlayerId(1), config).unwrap();
        assert_eq!(ensemble.action, Some(1));
        assert_eq!(ensemble.candidates[0].score_sum, 100);
        assert!(ensemble.excluded_actions.is_empty());
    }
}

#[test]
fn committed_tactical_choices_finish_before_scoring_a_shallow_horizon() {
    // Starting an exchange and its responses really consume depth. Exhaustion
    // must not make an unresolved stack or damage batch eligible for scoring.
    let root = graph(vec![
        step(0, false, &[(1, 1), (4, 1)]),
        step(999, true, &[(2, 1), (3, 1)]),
        step(50, false, &[]),
        step(30, false, &[]),
        step(10, false, &[]),
    ]);
    let mut nodes = (*root.nodes).clone();
    nodes[1].actor = PlayerId(2);
    let root = PlanningPosition {
        nodes: Arc::new(nodes),
        ..root
    };
    for depth in [1, 2] {
        let result = minimax(
            &root,
            &Value,
            PlayerId(1),
            SearchLimits {
                max_depth: depth,
                ..limits()
            },
        )
        .unwrap();
        assert_eq!(result.action, Some(1));
        assert_eq!(result.score, Some(SearchScore::heuristic(30)));
        assert_eq!(result.stats.planning_steps, 0);
    }
}

#[test]
fn interrupted_first_horizon_retains_only_candidates_completed_in_every_world() {
    let first = graph(vec![
        step(0, false, &[(1, 1), (2, 1), (3, 1)]),
        step(5, false, &[]),
        step(10, false, &[]),
        step(100, false, &[]),
    ]);
    let second = graph(vec![
        step(0, false, &[(1, 1), (2, 1), (3, 1)]),
        step(5, false, &[]),
        step(4, false, &[]),
        step(999, true, &[(4, 1)]),
        step(999, true, &[(5, 1)]),
        step(999, true, &[(6, 1)]),
        step(999, true, &[(7, 1)]),
        step(0, false, &[]),
    ]);
    let report = belief_minimax(
        &[first, second],
        &Value,
        PlayerId(1),
        SearchLimits {
            max_nodes: 6,
            ..limits()
        },
    )
    .unwrap();
    assert!(report.interrupted && report.truncated_actions);
    assert!(!report.no_progress);
    assert_eq!(report.completed_depth, 1);
    assert_eq!(report.action, Some(2));
    assert_eq!(
        report
            .candidates
            .iter()
            .map(|candidate| (candidate.action, candidate.score_sum))
            .collect::<Vec<_>>(),
        vec![(1, 10), (2, 14)]
    );
}

#[test]
fn interrupted_deeper_comparison_does_not_replace_a_completed_root_horizon() {
    let root = graph(vec![
        step(0, false, &[(1, 1), (2, 1)]),
        step(5, false, &[(3, 1), (4, 1)]),
        step(10, false, &[(5, 1)]),
        step(100, false, &[]),
        step(90, false, &[]),
        step(0, false, &[]),
    ]);
    let report = belief_minimax(
        &[root],
        &Value,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            max_nodes: 6,
            ..limits()
        },
    )
    .unwrap();
    assert!(report.interrupted);
    assert!(!report.truncated_actions);
    assert_eq!(report.completed_depth, 1);
    assert_eq!(report.action, Some(2));
    assert_eq!(
        report
            .candidates
            .iter()
            .map(|candidate| candidate.score_sum)
            .collect::<Vec<_>>(),
        vec![5, 10]
    );
}

#[test]
fn fresh_pending_root_uses_the_same_horizon_and_can_legitimately_cancel() {
    for (pass, expected) in [(0, 2), (80, 4)] {
        let mut root = payment(pass);
        root.current = 1;
        let result = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
        assert_eq!(result.action, Some(expected));
        assert_eq!(result.score.unwrap().value(), pass.max(50));
        let belief = belief_minimax(&[root], &Value, PlayerId(1), limits()).unwrap();
        assert_eq!(belief.action, Some(expected));
        let cancel = belief
            .candidates
            .iter()
            .find(|candidate| candidate.action == 0)
            .unwrap();
        assert_eq!(cancel.score_sum, i64::from(pass.max(50)));
    }
    // With sources already staged, the better real alternative is reached by
    // immediate cancellation; it is not excluded as an ancestor cycle.
    let mut staged = payment(80);
    staged.current = 4;
    let result = minimax(&staged, &Value, PlayerId(1), limits()).unwrap();
    assert_eq!(result.action, Some(0));
    assert_eq!(result.score.unwrap().value(), 80);
}

#[test]
fn a_root_reached_through_history_cannot_cancel_back_to_it() {
    // Passing (80) beats the cast (50), so a fresh pending root cancels. A
    // root reached from the settled decision, which already chose the cast,
    // treats cancelling back to it as a cycle and finishes the announcement.
    let mut root = payment(80);
    let settled = root.planning_cycle_key().unwrap();
    root.current = 1;
    let fresh = belief_minimax(&[root.clone()], &Value, PlayerId(1), limits()).unwrap();
    assert_eq!(fresh.action, Some(4));
    let committed =
        belief_minimax_after(&[root], &[vec![settled]], &Value, PlayerId(1), limits()).unwrap();
    assert_ne!(committed.action, Some(0));
    assert!(
        committed
            .candidates
            .iter()
            .all(|candidate| candidate.action != 0)
    );
    assert_eq!(committed.candidates[0].score_sum, 50);
    assert!(committed.excluded_actions.contains(&0));
    assert!(matches!(
        belief_minimax_after(
            &[payment(80)],
            &[Vec::new(), Vec::new()],
            &Value,
            PlayerId(1),
            limits()
        ),
        Err(SearchError::InvalidWorldCount)
    ));
}

#[test]
fn all_cycle_policy_result_is_explicit_and_has_no_game_score() {
    let root = graph(vec![step(100, false, &[(0, 0)])]);
    let report = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
    assert!(report.no_progress);
    assert!(!report.interrupted);
    assert!(report.action.is_none());
    assert!(report.score.is_none());
    let report = belief_minimax(&[root], &Value, PlayerId(1), limits()).unwrap();
    assert!(report.no_progress);
    assert!(report.action.is_none());
    assert!(report.candidates.is_empty());
    assert_eq!(report.excluded_actions, vec![0]);
}

#[test]
fn incomplete_cyclic_prefix_cannot_claim_no_progress() {
    let root = graph(vec![
        step(100, false, &[(0, 0), (1, 1)]),
        step(50, false, &[]),
    ]);
    let config = SearchLimits {
        actions_per_node: 1,
        ..limits()
    };
    let report = minimax(&root, &Value, PlayerId(1), config).unwrap();
    assert!(report.interrupted && report.truncated_actions);
    assert!(!report.no_progress);
    assert_eq!(report.completed_depth, 0);
    let belief = belief_minimax(&[root], &Value, PlayerId(1), config).unwrap();
    assert!(belief.interrupted && belief.truncated_actions);
    assert!(!belief.no_progress);
}

#[test]
fn shared_public_observation_does_not_certify_a_private_cycle() {
    let root = graph(vec![
        step(100, false, &[(1, 0)]),
        step(100, false, &[(2, 1)]),
        step(50, false, &[]),
    ]);
    let report = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
    assert_eq!(report.score.unwrap().value(), 50);
    assert_eq!(report.stats.cycle_exclusions, 0);
}

#[test]
fn cache_values_include_the_set_of_excluded_ancestors() {
    let root = graph(vec![
        step(0, false, &[(1, 0), (2, 0)]),
        step(0, false, &[(3, 0), (4, 1)]),
        step(0, false, &[(3, 0)]),
        step(0, false, &[(1, 0), (5, 1)]),
        step(10, false, &[]),
        step(5, false, &[]),
    ]);
    let cached =
        belief_minimax(std::slice::from_ref(&root), &Value, PlayerId(1), limits()).unwrap();
    let uncached = belief_minimax(
        &[root],
        &Value,
        PlayerId(1),
        SearchLimits {
            table_entries: 0,
            ..limits()
        },
    )
    .unwrap();
    let values = |report: &BeliefSearchReport<usize>| {
        report
            .candidates
            .iter()
            .map(|candidate| (candidate.action, candidate.score_sum))
            .collect::<Vec<_>>()
    };
    assert_eq!(values(&cached), vec![(1, 10), (2, 10)]);
    assert_eq!(values(&cached), values(&uncached));
}

#[test]
fn minimizing_actor_also_excludes_its_planning_loop() {
    let mut root = payment(100);
    let mut nodes = (*root.nodes).clone();
    for node in &mut nodes {
        node.actor = PlayerId(2);
    }
    root.nodes = Arc::new(nodes);
    let result = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
    assert_eq!(result.action, Some(1));
    assert_eq!(result.score.unwrap().value(), 50);
}

#[test]
fn zero_cost_frontier_with_different_action_mappings_is_rejected() {
    let first = graph(vec![
        step(0, false, &[(1, 0), (2, 1)]),
        step(999, true, &[(0, 0)]),
        step(1, false, &[]),
    ]);
    let second = graph(vec![
        step(0, false, &[(1, 0), (2, 1)]),
        step(999, true, &[(3, 1)]),
        step(1, false, &[]),
        step(90, false, &[]),
    ]);
    assert!(matches!(
        belief_minimax(&[first, second], &Value, PlayerId(1), limits()),
        Err(SearchError::ActionSetMismatch)
    ));
}

#[test]
fn unending_zero_horizon_planning_is_interrupted_with_bounded_recursion() {
    let mut nodes = (0..140)
        .map(|index| step(999, true, &[(index + 1, 0)]))
        .collect::<Vec<_>>();
    nodes.push(step(5, false, &[]));
    let root = graph(nodes);
    let result = minimax(&root, &Value, PlayerId(1), limits()).unwrap();
    assert!(result.interrupted);
    assert!(!result.no_progress);
    assert_eq!(result.completed_depth, 0);
    assert!(result.score.is_none());
    assert!(result.stats.nodes <= 128);
}

#[test]
fn planning_still_obeys_node_work_and_horizon_cost_contracts() {
    let root = payment(0);
    let result = minimax(
        &root,
        &Value,
        PlayerId(1),
        SearchLimits {
            max_nodes: 1,
            ..limits()
        },
    )
    .unwrap();
    assert!(result.interrupted);
    assert!(result.score.is_none());
    let invalid = graph(vec![step(0, false, &[(1, 2)]), step(50, false, &[])]);
    assert!(matches!(
        minimax(&invalid, &Value, PlayerId(1), limits()),
        Err(SearchError::HorizonCostViolation)
    ));
}
