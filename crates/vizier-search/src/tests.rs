use std::sync::Arc;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use super::*;

#[path = "ensemble_tests.rs"]
mod ensemble_tests;

struct Node {
    actor: u32,
    value: i32,
    children: Vec<usize>,
}

#[derive(Clone)]
struct Position {
    nodes: Arc<Vec<Node>>,
    current: usize,
    work: u32,
    tail_calls: Option<std::rc::Rc<std::cell::Cell<usize>>>,
}

struct Evaluator;

impl SearchEvaluator<i32> for Evaluator {
    fn evaluate(&self, value: &i32, _perspective: PlayerId) -> SearchScore {
        SearchScore::heuristic(*value)
    }
}

impl SearchPosition for Position {
    type Action = usize;
    type Observation = i32;
    type Error = ();

    fn actor(&self) -> PlayerId {
        PlayerId(self.nodes[self.current].actor)
    }
    fn terminal_score(&self, _perspective: PlayerId) -> Option<SearchScore> {
        self.nodes[self.current]
            .children
            .is_empty()
            .then(|| SearchScore::heuristic(self.nodes[self.current].value))
    }
    fn observe(&self, _viewer: PlayerId) -> i32 {
        self.nodes[self.current].value
    }
    fn transposition_key(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"search-fixture");
        hash.u64(u64::try_from(self.current).unwrap());
        hash.finish()
    }
    fn information_key(&self, _viewer: PlayerId) -> Hash256 {
        self.transposition_key()
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<usize>, ()> {
        let children = &self.nodes[self.current].children;
        Ok(SearchActions {
            actions: children.iter().take(limit).copied().collect(),
            complete: children.len() <= limit,
            enumeration_complete: children.len() <= limit,
        })
    }
    fn legal_actions_after(
        &self,
        already: usize,
        limit: usize,
    ) -> Result<Option<SearchActionTail<usize>>, ()> {
        let Some(calls) = &self.tail_calls else {
            return Ok(None);
        };
        calls.set(calls.get() + 1);
        let children = &self.nodes[self.current].children;
        let end = limit.min(children.len());
        assert!(already <= end);
        Ok(Some((
            end,
            SearchActions {
                actions: children[already..end].to_vec(),
                complete: end == children.len(),
                enumeration_complete: end == children.len(),
            },
        )))
    }
    fn fork_after(&self, action: &usize, budget: u32) -> Result<SearchTransition<Self>, ()> {
        if !self.nodes[self.current].children.contains(action) {
            return Err(());
        }
        if budget < self.work {
            return Ok(SearchTransition::WorkLimit { work_used: budget });
        }
        Ok(SearchTransition::Complete {
            position: Self {
                current: *action,
                ..self.clone()
            },
            work_used: self.work,
            horizon_cost: 1,
        })
    }
}

fn node(actor: u32, value: i32, children: &[usize]) -> Node {
    Node {
        actor,
        value,
        children: children.to_vec(),
    }
}

fn position(nodes: Vec<Node>) -> Position {
    Position {
        nodes: Arc::new(nodes),
        current: 0,
        work: 1,
        tail_calls: None,
    }
}

fn horizon_tree() -> Position {
    position(vec![
        node(1, 0, &[1, 2]),
        node(2, 8, &[3, 4]),
        node(2, 4, &[5, 6]),
        node(1, -9, &[]),
        node(1, 8, &[]),
        node(1, 4, &[]),
        node(1, 5, &[]),
    ])
}

/// A leaf value is asked to order the root's candidates, and the search
/// computes exactly that at every decision and keeps only the winner.
#[test]
fn minimax_reports_what_each_root_candidate_returned() {
    let root = horizon_tree();
    let report = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    // Both candidates the root offers are reported, in the order taken.
    assert_eq!(report.root_values.len(), 2);
    let chosen = report.action.expect("an action");
    let best = report
        .root_values
        .iter()
        .find(|(action, _)| *action == chosen)
        .expect("the chosen candidate is among them");
    assert_eq!(
        Some(best.1),
        report.score,
        "the winner's value is the root's"
    );
    // Every other candidate is known to be no better than the winner, which
    // is what a ranking target needs; alpha-beta leaves it a bound.
    assert!(
        report.root_values.iter().all(|(_, value)| *value <= best.1),
        "{:?}",
        report.root_values
    );
    // A search that completed no depth reports no candidates rather than a
    // partial ordering.
    let stopped = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            max_nodes: 1,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(stopped.interrupted);
    assert!(stopped.root_values.is_empty());
}

#[test]
fn minimax_looks_past_the_greedy_move_and_preserves_parent() {
    let root = horizon_tree();
    let before = root.transposition_key();
    let shallow = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    let deep = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(shallow.action, Some(1));
    assert_eq!(deep.action, Some(2));
    assert_eq!(deep.score, Some(SearchScore::heuristic(4)));
    assert_eq!(deep.completed_depth, 2);
    assert!(!deep.interrupted);
    assert_eq!(root.transposition_key(), before);
}

#[test]
fn minimax_uses_the_actual_actor_for_consecutive_choices() {
    let root = position(vec![
        node(1, 0, &[1, 2]),
        node(1, 0, &[3, 4]),
        node(2, 7, &[]),
        node(2, 2, &[]),
        node(2, 9, &[]),
    ]);
    let result = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.action, Some(1));
    assert_eq!(result.score, Some(SearchScore::heuristic(9)));
}

#[test]
fn interrupted_depth_never_replaces_the_last_completed_result() {
    let root = horizon_tree();
    for limits in [
        SearchLimits {
            max_depth: 4,
            max_nodes: 7,
            ..SearchLimits::default()
        },
        SearchLimits {
            max_depth: 4,
            max_rules_work: 3,
            ..SearchLimits::default()
        },
    ] {
        let result = minimax(&root, &Evaluator, PlayerId(1), limits).unwrap();
        assert!(result.interrupted);
        assert_eq!(result.completed_depth, 1);
        assert_eq!(result.action, Some(1));
        assert_eq!(result.score, Some(SearchScore::heuristic(8)));
        assert!(result.stats.nodes <= limits.max_nodes);
        assert!(result.stats.rules_work <= limits.max_rules_work);
    }
}

#[test]
fn exhausted_initial_budget_returns_no_unscored_recommendation() {
    let result = minimax(
        &horizon_tree(),
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_nodes: 1,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.action, None);
    assert_eq!(result.score, None);
    assert_eq!(result.completed_depth, 0);
    assert!(result.interrupted);
}

/// When no ply completes, the best candidate the first ply did reach is
/// offered separately, and `action` keeps meaning "a ply completed".
///
/// The first enumerated candidate here is the worst one. A caller that falls
/// back on enumeration order plays it; the learning harness did exactly that
/// on 41% of its searched decisions, and because enumeration puts the empty
/// attack and the empty block first, that fallback never attacked or blocked.
#[test]
fn an_unfinished_first_ply_still_offers_its_best_candidate() {
    let root = position(vec![
        node(1, 0, &[1, 2, 3, 4]),
        node(1, -50, &[]),
        node(1, 90, &[]),
        node(1, 30, &[]),
        node(1, 70, &[]),
    ]);
    let mut seen = 0;
    for max_nodes in 3..=4 {
        let result = minimax(
            &root,
            &Evaluator,
            PlayerId(1),
            SearchLimits {
                max_depth: 4,
                max_nodes,
                ..SearchLimits::default()
            },
        )
        .unwrap();
        if result.completed_depth != 0 {
            continue;
        }
        seen += 1;
        assert!(result.interrupted);
        assert_eq!(result.action, None, "nothing completed");
        assert_eq!(result.score, None);
        assert_eq!(
            result.partial_action,
            Some(2),
            "the best candidate reached, not the first enumerated, at {max_nodes} nodes"
        );
    }
    assert!(seen > 0, "no budget left the first ply unfinished");
    // A completed ply reports its answer as before and no partial one.
    let complete = minimax(&root, &Evaluator, PlayerId(1), SearchLimits::default()).unwrap();
    assert_eq!(complete.action, Some(2));
    assert_eq!(complete.partial_action, None);
}

#[test]
fn partial_action_sets_and_incomplete_rules_work_are_not_hidden() {
    let mut root = horizon_tree();
    let result = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            actions_per_node: 1,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(result.truncated_actions);
    root.work = 20;
    let result = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            work_per_transition: 5,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.completed_depth, 0);
    assert_eq!(result.stats.rules_work, 5);
    assert!(result.interrupted);
}

#[test]
fn alpha_beta_prunes_a_proven_inferior_reply() {
    let root = position(vec![
        node(1, 0, &[1, 2]),
        node(2, 4, &[3, 4]),
        node(2, 3, &[5, 6]),
        node(1, 4, &[]),
        node(1, 5, &[]),
        node(1, 3, &[]),
        node(1, 100, &[]),
    ]);
    let result = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            table_entries: 0,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.action, Some(1));
    assert_eq!(result.score, Some(SearchScore::heuristic(4)));
    assert!(result.stats.cutoffs > 0);
    assert!(
        result.stats.nodes < 3 + 7,
        "fewer visits than complete two-depth enumeration"
    );
}

#[test]
fn bounded_transpositions_reuse_shared_subtrees_without_changing_value() {
    let root = position(vec![
        node(1, 0, &[1, 2]),
        node(2, 0, &[3, 4]),
        node(2, 0, &[3, 4]),
        node(1, 0, &[5, 6]),
        node(1, 0, &[7, 8]),
        node(2, 4, &[]),
        node(2, 6, &[]),
        node(2, 1, &[]),
        node(2, 5, &[]),
    ]);
    let limits = SearchLimits {
        max_depth: 3,
        ..SearchLimits::default()
    };
    let cached = minimax(&root, &Evaluator, PlayerId(1), limits).unwrap();
    let uncached = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            table_entries: 0,
            ..limits
        },
    )
    .unwrap();
    assert_eq!(cached.score, uncached.score);
    assert!(cached.stats.cache_hits > 0);
    assert!(cached.stats.transitions < uncached.stats.transitions);
    let collisions = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            table_entries: 1,
            ..limits
        },
    )
    .unwrap();
    assert_eq!(collisions.score, uncached.score);
}

#[test]
fn a_passed_deadline_interrupts_the_search_at_once() {
    // A clock already past the deadline: the search reports interruption
    // and expands nothing, whatever its node budget allows.
    fn far_along() -> u64 {
        1_000_000
    }
    let root = horizon_tree();
    let report = minimax(
        &root,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            deadline: Some(super::Deadline {
                now_ms: far_along,
                end_ms: 1,
            }),
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(report.interrupted);
    assert_eq!(report.stats.nodes, 0);
}

/// A game's step position can use a different action type from its root decisions.
struct StepPosition(Position);

impl SearchPosition for StepPosition {
    type Action = u16;
    type Observation = i32;
    type Error = ();

    fn actor(&self) -> PlayerId {
        self.0.actor()
    }
    fn terminal_score(&self, player: PlayerId) -> Option<SearchScore> {
        self.0.terminal_score(player)
    }
    fn observe(&self, player: PlayerId) -> i32 {
        self.0.observe(player)
    }
    fn transposition_key(&self) -> Hash256 {
        self.0.transposition_key()
    }
    fn information_key(&self, player: PlayerId) -> Hash256 {
        self.0.information_key(player)
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<u16>, ()> {
        let actions = self.0.legal_actions(limit)?;
        Ok(SearchActions {
            actions: actions
                .actions
                .into_iter()
                .map(|action| u16::try_from(action).unwrap())
                .collect(),
            complete: actions.complete,
            enumeration_complete: actions.enumeration_complete,
        })
    }
    fn fork_after(&self, action: &u16, budget: u32) -> Result<SearchTransition<Self>, ()> {
        Ok(match self.0.fork_after(&usize::from(*action), budget)? {
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => SearchTransition::Complete {
                position: Self(position),
                work_used,
                horizon_cost,
            },
            SearchTransition::WorkLimit { work_used } => SearchTransition::WorkLimit { work_used },
            SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
        })
    }
}

#[test]
fn step_mcts_accepts_game_owned_positions_and_distinct_action_types() {
    let world = position(vec![
        node(1, 0, &[1, 2]),
        node(1, -800_000, &[]),
        node(1, 800_000, &[]),
    ]);
    let report = belief_mcts_steps(
        &[world],
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_nodes: 128,
            ..SearchLimits::default()
        },
        |position| StepPosition(position.clone()),
    )
    .unwrap();
    assert_eq!(report.action, Some(2));
    assert_eq!(report.samples, 1);
    assert!(report.stats.nodes <= 128);
}

#[test]
fn widening_with_a_stable_action_prefix_matches_full_enumeration() {
    // A wide reply makes the tree widen several times. The best reply for
    // the opponent is late enough to be absent from the first prefix.
    let replies: Vec<_> = (3..19).collect();
    let mut nodes = vec![node(1, 0, &[1, 2]), node(2, 100, &replies), node(2, 0, &[])];
    nodes.extend((0..16).map(|i| node(1, if i == 15 { -500 } else { 100 }, &[])));
    let mut world = position(nodes);
    let search = |world: &Position| {
        belief_mcts(
            std::slice::from_ref(world),
            &Evaluator,
            PlayerId(1),
            SearchLimits {
                max_nodes: 512,
                ..SearchLimits::default()
            },
        )
        .unwrap()
    };
    let full = search(&world);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    world.tail_calls = Some(calls.clone());
    let incremental = search(&world);
    assert!(calls.get() > 1);
    assert_eq!(incremental.action, full.action);
    assert_eq!(incremental.candidates, full.candidates);
    assert_eq!(incremental.stats, full.stats);
    assert_eq!(incremental.completed_depth, full.completed_depth);
    assert_eq!(incremental.truncated_actions, full.truncated_actions);
}
