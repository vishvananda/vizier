//! The proof search on small explicit game graphs.
use std::sync::Arc;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use super::*;

struct Node {
    actor: u32,
    outcome: Option<SearchScore>,
    children: Vec<usize>,
    complete: bool,
    /// A board the node shares with others of a mana loop, with its pool;
    /// zero for nodes that keep no pool.
    board: u64,
    pool: u32,
    resources: Option<Vec<u32>>,
    /// Won at once under an assumption of unbounded mana.
    wins_when_assumed: bool,
}

fn decides(actor: u32, children: &[usize]) -> Node {
    Node {
        actor,
        outcome: None,
        children: children.to_vec(),
        complete: true,
        board: 0,
        pool: 0,
        resources: None,
        wins_when_assumed: false,
    }
}

fn ends(outcome: SearchScore) -> Node {
    Node {
        actor: 1,
        outcome: Some(outcome),
        children: Vec::new(),
        complete: true,
        board: 0,
        pool: 0,
        resources: None,
        wins_when_assumed: false,
    }
}

/// A node of a mana loop: the same board as its fellows, a pool, and a win
/// that only unbounded mana reaches.
fn looping(actor: u32, board: u64, pool: u32, children: &[usize]) -> Node {
    Node {
        board,
        pool,
        wins_when_assumed: true,
        ..decides(actor, children)
    }
}

#[derive(Clone)]
struct Graph {
    nodes: Arc<Vec<Node>>,
    current: usize,
    assumed: bool,
    required_kind: usize,
    /// Loop steps an assumption stands in for: nodes not offered again.
    excluded: Vec<(u64, u32)>,
}

fn graph(nodes: Vec<Node>) -> Graph {
    Graph {
        nodes: Arc::new(nodes),
        current: 0,
        assumed: false,
        required_kind: 0,
        excluded: Vec::new(),
    }
}

/// A looping node's step: its board with its pool, unique in these graphs.
fn step_of(node: &Node) -> Option<(u64, u32)> {
    (node.board != 0).then_some((node.board, node.pool))
}

impl SearchPosition for Graph {
    type Action = usize;
    type Observation = ();
    type Error = ();

    fn actor(&self) -> PlayerId {
        PlayerId(self.nodes[self.current].actor)
    }
    fn terminal_score(&self, _perspective: PlayerId) -> Option<SearchScore> {
        let node = &self.nodes[self.current];
        if self.assumed && node.wins_when_assumed {
            return Some(SearchScore::WIN);
        }
        node.outcome
    }
    fn observe(&self, _viewer: PlayerId) {}
    fn transposition_key(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"proof-fixture");
        hash.u64(u64::try_from(self.current).unwrap());
        hash.bool(self.assumed);
        hash.finish()
    }
    fn resource_loop_witness(&self, _player: PlayerId) -> Option<(Hash256, Vec<u32>)> {
        let node = &self.nodes[self.current];
        if node.board == 0 {
            return None;
        }
        let mut hash = CanonicalHasher::new(b"proof-fixture-board");
        hash.u64(node.board);
        Some((
            hash.finish(),
            node.resources.clone().unwrap_or_else(|| vec![node.pool]),
        ))
    }
    fn arrival(&self) -> Option<(u64, u32)> {
        step_of(&self.nodes[self.current])
    }
    fn loop_step_of(&self, action: &usize) -> Option<(u64, u32)> {
        self.nodes.get(*action).and_then(step_of)
    }
    fn assume_unbounded_resources(
        &self,
        _player: PlayerId,
        kinds: &[usize],
        loop_steps: &[(u64, u32)],
    ) -> Option<Self> {
        (!self.assumed && kinds.contains(&self.required_kind)).then(|| Self {
            assumed: true,
            excluded: loop_steps.to_vec(),
            ..self.clone()
        })
    }
    fn information_key(&self, _viewer: PlayerId) -> Hash256 {
        self.transposition_key()
    }
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<usize>, ()> {
        let node = &self.nodes[self.current];
        Ok(SearchActions {
            actions: node
                .children
                .iter()
                .take(limit)
                .copied()
                .filter(|child| {
                    step_of(&self.nodes[*child]).is_none_or(|step| !self.excluded.contains(&step))
                })
                .collect(),
            complete: node.complete && node.children.len() <= limit,
            enumeration_complete: node.children.len() <= limit,
        })
    }
    fn fork_after(&self, action: &usize, _budget: u32) -> Result<SearchTransition<Self>, ()> {
        if !self.nodes[self.current].children.contains(action) {
            return Err(());
        }
        Ok(SearchTransition::Complete {
            position: Self {
                current: *action,
                ..self.clone()
            },
            work_used: 1,
            horizon_cost: 1,
        })
    }
}

fn limits(max_nodes: u64, max_depth: u16) -> ProofLimits {
    ProofLimits {
        max_nodes,
        max_depth,
        ..ProofLimits::default()
    }
}

#[test]
fn a_win_through_every_reply_is_proven_with_its_line() {
    // Player 1 chooses 1 or 2; after 1 player 2 can only lose, after 2
    // player 2 escapes through 6.
    let root = graph(vec![
        decides(1, &[1, 2]),
        decides(2, &[3, 4]),
        decides(2, &[5, 6]),
        ends(SearchScore::WIN),
        ends(SearchScore::WIN),
        ends(SearchScore::WIN),
        ends(SearchScore::LOSS),
    ]);
    let report = prove(&root, PlayerId(1), limits(1_000, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.line, vec![1, 3]);
    assert!(!report.interrupted);
}

#[test]
fn every_line_losing_is_refuted_and_a_draw_is_no_win() {
    let root = graph(vec![
        decides(1, &[1, 2]),
        ends(SearchScore::LOSS),
        decides(2, &[3, 4]),
        ends(SearchScore::WIN),
        ends(SearchScore::DRAW),
    ]);
    let report = prove(&root, PlayerId(1), limits(1_000, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Refuted);
    assert!(report.line.is_empty());
}

#[test]
fn the_depth_bound_leaves_a_deep_win_unknown() {
    let root = graph(vec![
        decides(1, &[1]),
        decides(1, &[2]),
        decides(1, &[3]),
        ends(SearchScore::WIN),
    ]);
    assert_eq!(
        prove(&root, PlayerId(1), limits(1_000, 2)).unwrap().value,
        ProofValue::Unknown
    );
    assert_eq!(
        prove(&root, PlayerId(1), limits(1_000, 3)).unwrap().value,
        ProofValue::Proven
    );
}

#[test]
fn an_incomplete_choice_never_refutes_and_a_budget_interrupts() {
    let mut nodes = vec![decides(1, &[1]), ends(SearchScore::LOSS)];
    nodes[0].complete = false;
    let report = prove(&graph(nodes), PlayerId(1), limits(1_000, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Unknown);
    assert!(!report.interrupted);
    let root = graph(vec![
        decides(1, &[1, 2]),
        decides(2, &[3]),
        ends(SearchScore::WIN),
        ends(SearchScore::WIN),
    ]);
    let report = prove(&root, PlayerId(1), limits(2, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Unknown);
    assert!(report.interrupted);
}

#[test]
fn a_proven_position_met_again_is_read_from_the_table() {
    // Both of player 1's routes reach node 3, proven once.
    let root = graph(vec![
        decides(1, &[1, 2]),
        decides(2, &[3]),
        decides(2, &[3]),
        decides(1, &[4]),
        ends(SearchScore::WIN),
    ]);
    let report = prove(&root, PlayerId(1), limits(1_000, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.line, vec![1, 3, 4]);
    // The first route proves the root; the second is never searched.
    assert_eq!(report.stats.cache_hits, 0);
    let refuted = graph(vec![
        decides(1, &[1, 2]),
        decides(2, &[3]),
        decides(2, &[3]),
        decides(1, &[4]),
        ends(SearchScore::LOSS),
    ]);
    let report = prove(&refuted, PlayerId(1), limits(1_000, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Refuted);
    assert_eq!(report.stats.cache_hits, 1);
}

#[test]
fn a_loop_back_to_the_line_is_refuted_without_spending_depth() {
    // The perspective can go back to the root or on to a win; going back is
    // no progress, so it is refuted at once and the win is read next.
    let position = graph(vec![
        decides(1, &[1]),
        decides(1, &[0, 2]),
        ends(SearchScore::WIN),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.line, vec![1, 2]);
    assert_eq!(report.stats.cycle_exclusions, 1);
    assert!(report.stats.nodes <= 4, "nodes {}", report.stats.nodes);
}

#[test]
fn a_loop_the_other_side_can_force_is_no_win() {
    // The opponent may go back to the root instead of on to the win, so
    // the perspective cannot force it.
    let position = graph(vec![
        decides(1, &[1]),
        decides(2, &[0, 2]),
        ends(SearchScore::WIN),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Refuted);
    assert_eq!(report.stats.cycle_exclusions, 1);
}

#[test]
fn a_refutation_by_a_loop_holds_on_its_line_only() {
    // Under an opponent's root, node 2 is first met below node 1 and is
    // refuted there only because its one reply goes back to node 1. Node 1
    // is then proven through its win, and node 4 reaches node 2 without
    // node 1 on the line: node 2 must be proven now, not read as refuted.
    let position = graph(vec![
        decides(2, &[1, 4]),
        decides(1, &[2, 3]),
        decides(2, &[1]),
        ends(SearchScore::WIN),
        decides(1, &[2]),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.line, vec![1, 3]);
}

#[test]
fn a_mana_loop_of_the_perspective_alone_is_assumed_and_proves() {
    // The perspective's own decisions lead from a board with no mana to the
    // same board with three: any amount is then assumed, and the win that
    // needs it is read at once instead of at the end of an endless chain.
    let position = graph(vec![
        looping(1, 7, 0, &[1]),
        looping(1, 7, 3, &[2]),
        looping(1, 7, 6, &[3]),
        looping(1, 7, 9, &[3]),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.line, vec![1]);
    assert_eq!(report.stats.planning_steps, 1);
    assert!(report.stats.nodes <= 3, "nodes {}", report.stats.nodes);
}

#[test]
fn a_loop_the_other_side_takes_part_in_is_not_assumed() {
    // The pool grew across the opponent's decision, so the perspective
    // cannot repeat it alone: no assumption, and the line ends in a loss.
    let position = graph(vec![
        looping(1, 7, 0, &[1]),
        looping(2, 7, 3, &[2]),
        ends(SearchScore::LOSS),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Refuted);
    assert_eq!(report.stats.planning_steps, 0);
}

#[test]
fn the_loop_steps_are_not_offered_again_under_the_assumption() {
    // Node 1 is reached by the loop's step and grows the pool; under the
    // assumption node 2, the same step again, is not offered, so the only
    // way on is node 3, a loss, and the position is refuted rather than
    // searched through the loop once more.
    let mut node = looping(1, 7, 3, &[2, 3]);
    node.wins_when_assumed = false;
    let mut again = looping(1, 7, 3, &[4]);
    again.wins_when_assumed = false;
    let position = graph(vec![
        looping(1, 7, 0, &[1]),
        node,
        again,
        ends(SearchScore::LOSS),
        ends(SearchScore::WIN),
    ]);
    let report = prove(&position, PlayerId(1), limits(1_000, 64)).unwrap();
    assert_eq!(report.value, ProofValue::Refuted);
    assert_eq!(report.stats.planning_steps, 1);
}

#[test]
fn a_passed_deadline_interrupts_the_proof_at_once() {
    fn far_along() -> u64 {
        1_000_000
    }
    let position = graph(vec![decides(1, &[1]), ends(SearchScore::WIN)]);
    let report = prove(
        &position,
        PlayerId(1),
        ProofLimits {
            deadline: Some(Deadline {
                now_ms: far_along,
                end_ms: 1,
            }),
            ..limits(1_000, 64)
        },
    )
    .unwrap();
    assert_eq!(report.value, ProofValue::Unknown);
    assert!(report.interrupted);
    assert_eq!(report.stats.nodes, 0);
}

struct Flat;

impl SearchEvaluator<()> for Flat {
    fn evaluate(&self, _observation: &(), _perspective: PlayerId) -> SearchScore {
        SearchScore::DRAW
    }
}

fn search_limits() -> SearchLimits {
    SearchLimits {
        max_depth: 6,
        max_nodes: 1_000,
        max_rules_work: 1_000,
        work_per_transition: 10,
        actions_per_node: 64,
        table_entries: 64,
        deadline: None,
    }
}

/// Facing a loss in every line, the search takes the line that loses
/// latest: an empty block that loses to this combat's damage scored the
/// same as a block that survives it and loses to a Fireball afterwards, and
/// the tie went to the empty block.
#[test]
fn a_search_facing_a_loss_in_every_line_loses_as_late_as_it_can() {
    // Neither declaration loses at once: the empty block loses two plies on,
    // when combat damage is dealt, and the block four plies on.
    let position = graph(vec![
        decides(1, &[1, 3]),
        decides(2, &[2]),
        ends(SearchScore::LOSS),
        decides(2, &[4]),
        decides(1, &[5]),
        decides(2, &[6]),
        ends(SearchScore::LOSS),
    ]);
    let report = minimax(&position, &Flat, PlayerId(1), search_limits()).unwrap();
    assert_eq!(report.action, Some(3));
    assert!(report.score.is_some_and(SearchScore::is_loss));
    let belief = belief_minimax(&[position], &Flat, PlayerId(1), search_limits()).unwrap();
    assert_eq!(belief.action, Some(3));
}

/// The mirror: of two wins the search takes the nearer.
#[test]
fn a_search_with_two_wins_takes_the_nearer() {
    let position = graph(vec![
        decides(1, &[1, 5]),
        decides(2, &[2]),
        decides(1, &[3]),
        decides(2, &[4]),
        ends(SearchScore::WIN),
        decides(2, &[6]),
        ends(SearchScore::WIN),
    ]);
    let report = minimax(&position, &Flat, PlayerId(1), search_limits()).unwrap();
    assert_eq!(report.action, Some(5));
    assert!(report.score.is_some_and(SearchScore::is_win));
    let belief = belief_minimax(&[position], &Flat, PlayerId(1), search_limits()).unwrap();
    assert_eq!(belief.action, Some(5));
}

/// Values added across worlds are chances to win: a lead of
/// `PROBABILITY_UNITS` counts three in four, decided games keep their
/// distance, and the scale keeps every order the raw values had.
#[test]
fn a_calibrated_score_is_a_chance_to_win() {
    let lead = i32::try_from(PROBABILITY_UNITS).unwrap();
    assert_eq!(SearchScore::heuristic(0).calibrated(), SearchScore::DRAW);
    assert_eq!(
        SearchScore::heuristic(lead).calibrated().value(),
        (SearchScore::WIN.value() - SearchScore::DECIDED_BAND) / 2
    );
    assert_eq!(
        SearchScore::heuristic(-lead).calibrated().value(),
        -(SearchScore::WIN.value() - SearchScore::DECIDED_BAND) / 2
    );
    for decided in [
        SearchScore::LOSS.at_distance(3),
        SearchScore::WIN.at_distance(5),
    ] {
        assert_eq!(decided.calibrated(), decided);
    }
    let mut last = SearchScore::LOSS;
    for value in (-20_000..=20_000).step_by(250) {
        let calibrated = SearchScore::heuristic(value).calibrated();
        assert!(calibrated > last && !calibrated.is_win() && !calibrated.is_loss());
        last = calibrated;
    }
}

#[test]
fn resource_growth_supports_eleven_kinds_without_a_bitmask() {
    let mut first = looping(1, 7, 0, &[1]);
    first.resources = Some(vec![0; 11]);
    let mut second = looping(1, 7, 3, &[2]);
    let mut pool = vec![0; 11];
    pool[10] = 3;
    second.resources = Some(pool);
    let mut position = graph(vec![first, second, ends(SearchScore::LOSS)]);
    position.required_kind = 10;
    let report = prove(&position, PlayerId(1), limits(100, 8)).unwrap();
    assert_eq!(report.value, ProofValue::Proven);
    assert_eq!(report.stats.planning_steps, 1);
}

#[test]
fn changed_resource_dimensions_or_a_decrease_never_certify_growth() {
    for (before, after) in [
        (vec![0, 1], vec![3]),
        (vec![0], vec![3, 0]),
        (vec![0, 1], vec![3, 0]),
        (vec![1, 1], vec![1, 1]),
    ] {
        let mut first = looping(1, 7, 0, &[1]);
        first.resources = Some(before);
        let mut second = looping(1, 7, 3, &[2]);
        second.resources = Some(after);
        let position = graph(vec![first, second, ends(SearchScore::LOSS)]);
        let report = prove(&position, PlayerId(1), limits(100, 8)).unwrap();
        assert_eq!(report.value, ProofValue::Refuted);
        assert_eq!(report.stats.planning_steps, 0);
    }
}
