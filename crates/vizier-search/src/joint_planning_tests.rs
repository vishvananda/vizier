use std::sync::Arc;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use crate::{
    BeliefSearchReport, SearchActions, SearchError, SearchEvaluator, SearchLimits, SearchPosition,
    SearchScore, SearchTransition, belief_minimax, minimax,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Cast,
    Pay,
    Commit,
    Cancel,
    Pass,
}

#[derive(Clone)]
struct Node {
    actor: PlayerId,
    information: u64,
    cycle: u64,
    value: i32,
    planning: bool,
    edges: Vec<(Action, usize, u16)>,
    complete: bool,
    enumeration_complete: bool,
}

#[derive(Clone)]
struct World {
    nodes: Arc<Vec<Node>>,
    current: usize,
    identity: u64,
}

struct Value;

impl SearchEvaluator<i32> for Value {
    fn evaluate(&self, value: &i32, _: PlayerId) -> SearchScore {
        assert_ne!(*value, 999, "unfinished planning is not an evaluable leaf");
        SearchScore::heuristic(*value)
    }
}

impl SearchPosition for World {
    type Action = Action;
    type Observation = i32;
    type Error = ();

    fn actor(&self) -> PlayerId {
        self.nodes[self.current].actor
    }

    fn terminal_score(&self, _: PlayerId) -> Option<SearchScore> {
        let node = &self.nodes[self.current];
        node.edges
            .is_empty()
            .then(|| SearchScore::heuristic(node.value))
    }

    fn observe(&self, _: PlayerId) -> i32 {
        self.nodes[self.current].value
    }

    fn transposition_key(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"joint-fixture-private");
        hash.u64(self.identity);
        hash.u64(u64::try_from(self.current).unwrap());
        hash.finish()
    }

    fn information_key(&self, _: PlayerId) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"joint-fixture-information");
        hash.u64(self.nodes[self.current].information);
        hash.finish()
    }

    fn planning_cycle_key(&self) -> Option<Hash256> {
        let mut hash = CanonicalHasher::new(b"joint-fixture-cycle");
        hash.u64(self.identity);
        hash.u64(self.nodes[self.current].cycle);
        Some(hash.finish())
    }

    fn requires_horizon_completion(&self) -> bool {
        self.nodes[self.current].planning
    }

    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Action>, ()> {
        let node = &self.nodes[self.current];
        Ok(SearchActions {
            actions: node.edges.iter().take(limit).map(|edge| edge.0).collect(),
            complete: node.complete && node.edges.len() <= limit,
            enumeration_complete: node.enumeration_complete && node.edges.len() <= limit,
        })
    }

    fn fork_after(&self, action: &Action, budget: u32) -> Result<SearchTransition<Self>, ()> {
        if budget == 0 {
            return Ok(SearchTransition::WorkLimit { work_used: 0 });
        }
        let (_, next, cost) = self.nodes[self.current]
            .edges
            .iter()
            .find(|edge| edge.0 == *action)
            .ok_or(())?;
        Ok(SearchTransition::Complete {
            position: Self {
                current: *next,
                ..self.clone()
            },
            work_used: 1,
            horizon_cost: *cost,
        })
    }
}

fn node(id: u64, value: i32, edges: &[(Action, usize, u16)]) -> Node {
    Node {
        actor: PlayerId(1),
        information: id,
        cycle: id,
        value,
        planning: value == 999,
        edges: edges.to_vec(),
        complete: true,
        enumeration_complete: true,
    }
}

fn payment(cast_value: i32, identity: u64) -> World {
    use Action::{Cancel, Cast, Commit, Pass, Pay};
    let mut nodes = vec![
        node(0, 0, &[(Cast, 1, 0), (Pass, 6, 1)]),
        node(1, 999, &[(Pay, 3, 0), (Cancel, 0, 0)]),
        node(2, 999, &[(Pay, 4, 0), (Cancel, 0, 0)]),
        node(3, 999, &[(Pay, 4, 0)]),
        node(4, 999, &[(Commit, 5, 1)]),
        node(5, cast_value, &[]),
        node(6, 58, &[]),
    ];
    // A fresh imported payment and the planned child have equal public facts,
    // but the explicit policy defers Cancel only in the latter path context.
    nodes[3].information = 2;
    nodes[3].complete = false;
    nodes[4].complete = false;
    World {
        nodes: Arc::new(nodes),
        current: 2,
        identity,
    }
}

fn limits() -> SearchLimits {
    SearchLimits {
        max_depth: 3,
        max_nodes: 1000,
        max_rules_work: 10_000,
        ..SearchLimits::default()
    }
}

fn search(worlds: &[World], limits: SearchLimits) -> BeliefSearchReport<Action> {
    belief_minimax(worlds, &Value, PlayerId(1), limits).unwrap()
}

fn values(report: &BeliefSearchReport<Action>) -> Vec<(Action, i64)> {
    report
        .candidates
        .iter()
        .map(|entry| (entry.action, entry.score_sum))
        .collect()
}

#[test]
fn joint_planning_does_not_credit_private_cancel_then_recommit_choices() {
    let worlds = [payment(50, 1), payment(147, 2)];
    for table_entries in [0, 128] {
        let config = SearchLimits {
            table_entries,
            ..limits()
        };
        let report = search(&worlds, config);
        assert_eq!(report.completed_depth, 3);
        assert_eq!(report.action, Some(Action::Pay));
        assert_eq!(
            values(&report),
            vec![(Action::Pay, 197), (Action::Cancel, 197)]
        );
        assert_eq!(report.candidates[1].worst.value(), 50);
        assert_eq!(report.candidates[1].best.value(), 147);
        assert!(report.truncated_actions && !report.interrupted);

        // The single-world algorithm intentionally retains its original optimum.
        let individual: i32 = worlds
            .iter()
            .map(|world| {
                minimax(world, &Value, PlayerId(1), config)
                    .unwrap()
                    .score
                    .unwrap()
                    .value()
            })
            .sum();
        assert_eq!(individual, 205);
        let mut settled = worlds.clone();
        for world in &mut settled {
            world.current = 0;
        }
        let before = search(&settled, config);
        assert_eq!(
            values(&before),
            vec![(Action::Cast, 197), (Action::Pass, 116)]
        );
    }
    assert_eq!(worlds[0].current, 2);
    assert_eq!(worlds[1].current, 2);
}

#[test]
fn joint_planning_retains_useful_fresh_cancellation_and_shared_replanning() {
    let report = search(&[payment(50, 1), payment(50, 2)], limits());
    assert_eq!(report.action, Some(Action::Cancel));
    assert_eq!(
        values(&report),
        vec![(Action::Pay, 100), (Action::Cancel, 116)]
    );

    let mut worlds = [payment(50, 1), payment(147, 2)];
    for world in &mut worlds {
        let nodes = Arc::make_mut(&mut world.nodes);
        nodes.push(node(7, 999, &[(Action::Commit, 8, 1)]));
        nodes.push(node(8, nodes[5].value - 20, &[]));
        nodes[2].edges[0].1 = 7; // An externally staged wasteful payment.
    }
    let report = search(&worlds, limits());
    assert_eq!(report.action, Some(Action::Cancel));
    assert_eq!(
        values(&report),
        vec![(Action::Pay, 157), (Action::Cancel, 197)]
    );
}

fn cyclic_prefix(exhausted: bool) -> World {
    let mut nodes = vec![
        node(0, 0, &[(Action::Cast, 1, 0), (Action::Pass, 2, 1)]),
        node(1, 999, &[(Action::Cancel, 0, 0)]),
        node(2, 7, &[]),
    ];
    nodes[1].complete = false;
    nodes[1].enumeration_complete = exhausted;
    World {
        nodes: Arc::new(nodes),
        current: 0,
        identity: 1,
    }
}

#[test]
fn joint_planning_distinguishes_exhausted_policy_cycles_from_unknown_prefixes() {
    for table_entries in [0, 128] {
        let config = SearchLimits {
            table_entries,
            ..limits()
        };
        let root = cyclic_prefix(true);
        let report = search(&[root.clone(), root], config);
        assert_eq!(report.action, Some(Action::Pass));
        assert_eq!(report.excluded_actions, vec![Action::Cast]);
        assert_eq!(values(&report), vec![(Action::Pass, 14)]);
        assert!(report.truncated_actions && !report.interrupted);
        assert!(report.stats.cycle_exclusions > 0);
        let root = cyclic_prefix(false);
        let report = search(&[root.clone(), root], config);
        assert_eq!(report.completed_depth, 1);
        assert_eq!(values(&report), vec![(Action::Pass, 14)]);
        assert!(report.interrupted && report.truncated_actions && !report.no_progress);
        assert!(report.excluded_actions.is_empty());
    }
}

#[test]
fn joint_planning_preserves_completed_prefix_and_deeper_horizon_on_interruption() {
    let mut root = cyclic_prefix(false);
    Arc::make_mut(&mut root.nodes)[0].edges.swap(0, 1);
    let report = search(&[root.clone(), root], limits());
    assert_eq!(report.completed_depth, 1);
    assert_eq!(values(&report), vec![(Action::Pass, 14)]);
    assert!(report.interrupted && report.truncated_actions);

    let worlds = [payment(50, 1), payment(147, 2)];
    let first = search(
        &worlds,
        SearchLimits {
            max_depth: 1,
            ..limits()
        },
    );
    let report = search(
        &worlds,
        SearchLimits {
            // Each shared edge charges both worlds, whereas cycle detection
            // can stop node entry after the first world proves a repeated key.
            max_rules_work: first.stats.rules_work / 2,
            ..limits()
        },
    );
    assert_eq!(report.completed_depth, 1);
    assert!(report.interrupted);
    assert_eq!(values(&report), values(&first));
}

#[test]
fn joint_planning_enforces_per_world_node_work_and_path_limits() {
    let worlds = [payment(50, 1), payment(147, 2)];
    for config in [
        SearchLimits {
            max_nodes: 1,
            ..limits()
        },
        SearchLimits {
            max_rules_work: 1,
            ..limits()
        },
    ] {
        let report = search(&worlds, config);
        assert_eq!(report.completed_depth, 0);
        assert!(report.interrupted && !report.no_progress);
        assert!(report.stats.nodes <= 2 * config.max_nodes);
        assert!(report.stats.rules_work <= 2 * config.max_rules_work);
    }
    let mut nodes = (0..140)
        .map(|index| {
            node(
                u64::try_from(index).unwrap(),
                999,
                &[(Action::Pay, index + 1, 0)],
            )
        })
        .collect::<Vec<_>>();
    nodes.push(node(140, 1, &[]));
    let root = World {
        nodes: Arc::new(nodes),
        current: 0,
        identity: 1,
    };
    let report = search(&[root.clone(), root], limits());
    assert_eq!(report.completed_depth, 0);
    assert!(report.interrupted && !report.no_progress);
    assert!(report.stats.nodes <= 2 * 128);
}

#[test]
fn joint_planning_rejects_inconsistent_zero_cost_frontiers() {
    for variant in 0..4 {
        let mut worlds = [payment(50, 1), payment(147, 2)];
        let nodes = Arc::make_mut(&mut worlds[1].nodes);
        match variant {
            0 => nodes[4].actor = PlayerId(2),
            1 => nodes[4].information += 10,
            2 => nodes[4].edges.push((Action::Cancel, 0, 0)),
            _ => nodes[2].edges[0].2 = 1,
        }
        let result = belief_minimax(&worlds, &Value, PlayerId(1), limits());
        match variant {
            0 | 1 => assert!(matches!(result, Err(SearchError::InformationMismatch))),
            2 => assert!(matches!(result, Err(SearchError::ActionSetMismatch))),
            _ => assert!(matches!(result, Err(SearchError::HorizonCostViolation))),
        }
    }
}

#[test]
fn joint_planning_common_action_cycle_in_one_world_excludes_whole_candidate() {
    let nodes = vec![
        node(0, 0, &[(Action::Cast, 1, 0), (Action::Pass, 3, 1)]),
        node(1, 999, &[(Action::Cancel, 2, 0)]),
        node(2, 0, &[(Action::Cast, 1, 0), (Action::Pass, 3, 1)]),
        node(3, 7, &[]),
    ];
    let first = World {
        nodes: Arc::new(nodes),
        current: 0,
        identity: 1,
    };
    let mut worlds = [first.clone(), first];
    for world in &mut worlds {
        Arc::make_mut(&mut world.nodes)[2].information = 0;
    }
    Arc::make_mut(&mut worlds[0].nodes)[2].cycle = 0;
    let report = search(&worlds, limits());
    assert_eq!(report.excluded_actions, vec![Action::Cast]);
    assert_eq!(values(&report), vec![(Action::Pass, 14)]);
    assert!(!report.interrupted);
}

#[test]
fn first_horizon_reserves_work_for_later_scored_root_candidates() {
    let mut nodes = vec![node(0, 0, &[(Action::Cast, 1, 0), (Action::Pass, 21, 1)])];
    for index in 1..20 {
        nodes.push(node(
            u64::try_from(index).unwrap(),
            999,
            &[(Action::Pay, index + 1, u16::from(index == 19))],
        ));
    }
    nodes.push(node(20, 900, &[]));
    nodes.push(node(21, 7, &[]));
    let first = World {
        nodes: Arc::new(nodes),
        current: 0,
        identity: 1,
    };
    let second = World {
        identity: 2,
        ..first.clone()
    };
    let worlds = [first, second];
    for config in [
        SearchLimits {
            max_nodes: 12,
            ..limits()
        },
        SearchLimits {
            max_rules_work: 12,
            ..limits()
        },
    ] {
        let report = search(&worlds, config);
        assert_eq!(report.completed_depth, 1);
        assert_eq!(report.action, Some(Action::Pass));
        assert_eq!(values(&report), vec![(Action::Pass, 14)]);
        assert!(report.interrupted && report.truncated_actions && !report.no_progress);
        assert!(report.excluded_actions.is_empty());
        assert!(report.stats.nodes <= 2 * config.max_nodes);
        assert!(report.stats.rules_work <= 2 * config.max_rules_work);
        assert_eq!(worlds[0].current, 0);
        assert_eq!(worlds[1].current, 0);
    }
    let complete = search(&worlds, limits());
    assert_eq!(complete.action, Some(Action::Cast));
    assert_eq!(
        values(&complete),
        vec![(Action::Cast, 1800), (Action::Pass, 14)]
    );
    assert!(!complete.interrupted);
}
