//! Monte Carlo tree search over the sampled worlds, as an alternative to the
//! iterative-deepening alpha-beta search. Each world grows its own tree by
//! PUCT selection; a leaf is valued by the evaluator once the exchange under
//! way has played out, as an alpha-beta leaf is, and squashed to a win
//! probability. There is no learned prior yet: a node's actions are weighted
//! by the rank the position's own ordering gives them. The worlds' root
//! values are summed as the belief search sums its candidates, so a caller
//! reads the same report.
use super::ensemble::{BeliefActionValue, BeliefSearchReport, common_actions};
use super::minimax::Runner;
use super::{SearchError, SearchEvaluator, SearchLimits, SearchPosition, SearchScore, SearchStats};
use std::ops::Add as _;
use vizier_core::PlayerId;

/// Evaluator units a win probability of 73% stands for.
const SCALE: f64 = 600.0;
/// Exploration weight of the PUCT bound.
const EXPLORATION: f64 = 1.5;
/// How much worse than its parent an unvisited child is assumed to be, so a
/// node of 256 attacks does not try each before going deeper.
const FIRST_PLAY_REDUCTION: f64 = 0.1;
/// Longest path a playout follows.
const MAX_PATH: usize = 96;

thread_local! {
    static SELECTED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Sets whether this thread's belief searches use MCTS: `Some` as said,
/// `None` the default. A harness comparing the two sets it for each seat.
pub fn set_mcts(selected: Option<bool>) {
    SELECTED.set(selected);
}

/// Whether belief searches on this thread use MCTS over single steps below
/// the root, the default MCTS; `VIZIER_MCTS=decisions` keeps whole
/// decisions throughout.
#[must_use]
pub fn mcts_steps_selected() -> bool {
    static DECISIONS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    mcts_selected()
        && !*DECISIONS.get_or_init(|| std::env::var("VIZIER_MCTS").as_deref() == Ok("decisions"))
}

/// Whether belief searches on this thread use MCTS: as this thread was
/// told, or under `VIZIER_MCTS`.
pub(super) fn mcts_selected() -> bool {
    static ENV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    SELECTED
        .get()
        .unwrap_or_else(|| *ENV.get_or_init(|| std::env::var_os("VIZIER_MCTS").is_some()))
}

fn probability(score: SearchScore) -> f64 {
    if score.is_win() {
        return 1.0;
    }
    if score.is_loss() {
        return 0.0;
    }
    1.0 / (1.0 + (-f64::from(score.value()) / SCALE).exp())
}

#[expect(clippy::cast_possible_truncation, reason = "clamped to the score band")]
fn score(probability: f64) -> SearchScore {
    let clamped = probability.clamp(1e-6, 1.0 - 1e-6);
    let value = (SCALE * (clamped / (1.0 - clamped)).ln()).clamp(
        f64::from(SearchScore::LOSS.value()) + 1.0,
        f64::from(SearchScore::WIN.value()) - 1.0,
    );
    SearchScore(value.round() as i32)
}

struct Child<A> {
    action: A,
    prior: f64,
    visits: u32,
    /// Summed win probability of the perspective.
    value: f64,
    node: Option<usize>,
    /// The action does not replay here; never selected again.
    dead: bool,
}

/// A node's position: the world's root, borrowed, or a position a playout
/// reached.
enum Held<'a, P> {
    Root(&'a P),
    Reached(P),
}

impl<P> Held<'_, P> {
    fn get(&self) -> &P {
        match self {
            Self::Root(position) => position,
            Self::Reached(position) => position,
        }
    }
}

struct Node<'a, P: SearchPosition> {
    /// The position, while it is held: the root always, others while the
    /// cache keeps them.
    position: Option<Held<'a, P>>,
    /// The node this one was reached from, and by which of its children.
    parent: Option<(usize, usize)>,
    children: Vec<Child<P::Action>>,
    expanded: bool,
    /// How many decisions the node has listed, and whether that was all.
    width: usize,
    complete: bool,
    /// The perspective's value when the node is a leaf that cannot grow:
    /// terminal, out of path, or a planning cycle.
    fixed: Option<f64>,
    visits: u32,
    value: f64,
    lru_prev: Option<usize>,
    lru_next: Option<usize>,
    lru_in: bool,
}

struct Tree<'a, P: SearchPosition, E> {
    nodes: Vec<Node<'a, P>>,
    runner: Runner<'a, P, E>,
    evaluator: &'a E,
    perspective: PlayerId,
    limits: SearchLimits,
    expansions: u64,
    /// Intrusive O(1) doubly-linked LRU list of nodes holding a reached
    /// position, least recently used at `lru_head` and most recent at
    /// `lru_tail`.
    lru_head: Option<usize>,
    lru_tail: Option<usize>,
    lru_len: usize,
    capacity: usize,
    /// Playouts run, each counted against the budget too: one that reaches
    /// a terminal or a cycle grows nothing, and a winning line would
    /// otherwise be chosen forever.
    playouts: u64,
    /// Reusable per-playout scratch buffers so playouts do not reallocate.
    playout_entered: Vec<usize>,
    playout_edges: Vec<(usize, usize)>,
    playout_ancestors: std::collections::BTreeSet<vizier_core::Hash256>,
}

impl<'a, P: SearchPosition, E: SearchEvaluator<P::Observation>> Tree<'a, P, E> {
    fn new(
        root: Held<'a, P>,
        evaluator: &'a E,
        perspective: PlayerId,
        limits: SearchLimits,
    ) -> Self {
        let mut runner_limits = limits;
        runner_limits.table_entries = limits.table_entries.min(256);
        Self {
            nodes: vec![Node {
                position: Some(root),
                parent: None,
                children: Vec::new(),
                expanded: false,
                width: 0,
                complete: false,
                fixed: None,
                visits: 0,
                value: 0.0,
                lru_prev: None,
                lru_next: None,
                lru_in: false,
            }],
            runner: Runner::new(evaluator, perspective, runner_limits),
            evaluator,
            perspective,
            limits,
            expansions: 0,
            lru_head: None,
            lru_tail: None,
            lru_len: 0,
            capacity: cache_capacity(),
            playouts: 0,
            playout_entered: Vec::with_capacity(32),
            playout_edges: Vec::with_capacity(32),
            playout_ancestors: std::collections::BTreeSet::new(),
        }
    }

    #[inline]
    fn lru_push_back(&mut self, index: usize) {
        let prev = self.lru_tail;
        self.nodes[index].lru_prev = prev;
        self.nodes[index].lru_next = None;
        self.nodes[index].lru_in = true;
        if let Some(tail) = prev {
            self.nodes[tail].lru_next = Some(index);
        } else {
            self.lru_head = Some(index);
        }
        self.lru_tail = Some(index);
        self.lru_len += 1;
    }

    #[inline]
    fn lru_touch(&mut self, index: usize) {
        if !self.nodes[index].lru_in || self.lru_tail == Some(index) {
            return;
        }
        let prev = self.nodes[index].lru_prev;
        let next = self.nodes[index].lru_next;
        if let Some(p) = prev {
            self.nodes[p].lru_next = next;
        } else {
            self.lru_head = next;
        }
        if let Some(n) = next {
            self.nodes[n].lru_prev = prev;
        }
        let tail = self.lru_tail;
        self.nodes[index].lru_prev = tail;
        self.nodes[index].lru_next = None;
        if let Some(t) = tail {
            self.nodes[t].lru_next = Some(index);
        } else {
            self.lru_head = Some(index);
        }
        self.lru_tail = Some(index);
    }

    #[inline]
    fn lru_pop_front(&mut self) -> Option<usize> {
        let head = self.lru_head?;
        let next = self.nodes[head].lru_next;
        self.lru_head = next;
        if let Some(n) = next {
            self.nodes[n].lru_prev = None;
        } else {
            self.lru_tail = None;
        }
        self.nodes[head].lru_prev = None;
        self.nodes[head].lru_next = None;
        self.nodes[head].lru_in = false;
        self.lru_len -= 1;
        Some(head)
    }

    /// Makes sure the node at `index` holds its position, rebuilding it
    /// from its parent's by its action. A rebuild spends a node. False when
    /// the action no longer replays.
    fn hold(&mut self, index: usize) -> Result<bool, SearchError<P::Error>> {
        if self.nodes[index].position.is_some() {
            self.lru_touch(index);
            return Ok(true);
        }
        let Some((parent, chosen)) = self.nodes[index].parent else {
            return Ok(false);
        };
        if !self.hold(parent)? {
            return Ok(false);
        }
        let action = self.nodes[parent].children[chosen].action.clone();
        self.runner.stats.nodes += 1;
        let reached = {
            let Self { nodes, runner, .. } = &mut *self;
            runner.expand(position_of(nodes, parent), &action)?
        };
        let Some((position, _)) = reached else {
            return Ok(false);
        };
        self.keep(index, position);
        Ok(true)
    }

    /// Holds `position` at `index`, dropping the least recently used
    /// position past the cache's capacity.
    fn keep(&mut self, index: usize, position: P) {
        self.nodes[index].position = Some(Held::Reached(position));
        if self.nodes[index].lru_in {
            self.lru_touch(index);
        } else {
            self.lru_push_back(index);
        }
        while self.lru_len > self.capacity {
            if let Some(dropped) = self.lru_pop_front() {
                self.nodes[dropped].position = None;
            }
        }
    }

    fn spent(&self) -> bool {
        self.runner.stats.nodes >= self.limits.max_nodes
            || self.playouts >= self.limits.max_nodes
            || self.limits.deadline.is_some_and(super::Deadline::passed)
    }

    /// Gives `index` children up to the width its visits allow, weighted by
    /// rank; the root takes every action the worlds share at once. A node
    /// widens as it is visited: listing a position's decisions announces
    /// each one to find its completions, and every node a tree revisits is
    /// one whose decisions it lists, so listing them all at once cost MCTS
    /// nine tenths of its time on a wide board, and its memory.
    fn widen(
        &mut self,
        index: usize,
        only: Option<&[P::Action]>,
    ) -> Result<(), SearchError<P::Error>> {
        let width = widening(self.nodes[index].visits).min(self.limits.actions_per_node);
        let existing_len = self.nodes[index].children.len();
        if only.is_none()
            && existing_len > 0
            && let Some((total_count, tail)) = position_of(&self.nodes, index)
                .legal_actions_after(existing_len, width)
                .map_err(SearchError::Position)?
        {
            let count = total_count.min(width);
            self.nodes[index].complete = tail.enumeration_complete && total_count <= width;
            self.nodes[index].width = width;
            let total = (0..count)
                .map(|rank| {
                    1.0 / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                        .add(1.0)
                        .sqrt()
                })
                .sum::<f64>()
                .max(f64::MIN_POSITIVE);
            let node = &mut self.nodes[index];
            for rank in 0..existing_len.min(count) {
                let weight = 1.0
                    / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                        .add(1.0)
                        .sqrt();
                node.children[rank].prior = weight / total;
            }
            if count > existing_len {
                node.children.reserve(count - existing_len);
                for (offset, action) in tail
                    .actions
                    .into_iter()
                    .take(count - existing_len)
                    .enumerate()
                {
                    let rank = existing_len + offset;
                    let weight = 1.0
                        / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                            .add(1.0)
                            .sqrt();
                    let prior = weight / total;
                    node.children.push(Child {
                        action,
                        prior,
                        visits: 0,
                        value: 0.0,
                        node: None,
                        dead: false,
                    });
                }
            }
            node.expanded = true;
            return Ok(());
        }
        let actions: Vec<P::Action> = if let Some(only) = only {
            self.nodes[index].complete = true;
            only.to_vec()
        } else {
            let available = position_of(&self.nodes, index)
                .legal_actions(width)
                .map_err(SearchError::Position)?;
            self.nodes[index].complete =
                available.enumeration_complete && available.actions.len() <= width;
            available.actions.into_iter().take(width).collect()
        };
        self.nodes[index].width = width;
        let count = actions.len();
        let total = (0..count)
            .map(|rank| {
                1.0 / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                    .add(1.0)
                    .sqrt()
            })
            .sum::<f64>()
            .max(f64::MIN_POSITIVE);
        let node = &mut self.nodes[index];
        if count > existing_len {
            node.children.reserve(count - existing_len);
        }
        for (rank, action) in actions.into_iter().enumerate() {
            let weight = 1.0
                / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                    .add(1.0)
                    .sqrt();
            let prior = weight / total;
            if rank < existing_len && node.children[rank].action == action {
                node.children[rank].prior = prior;
            } else if existing_len > 0
                && let Some(child) = node.children[..existing_len]
                    .iter_mut()
                    .find(|child| child.action == action)
            {
                child.prior = prior;
            } else if node.children[existing_len..]
                .iter_mut()
                .find(|child| child.action == action)
                .map(|child| {
                    child.prior = prior;
                })
                .is_none()
            {
                node.children.push(Child {
                    action,
                    prior,
                    visits: 0,
                    value: 0.0,
                    node: None,
                    dead: false,
                });
            }
        }
        node.expanded = true;
        Ok(())
    }

    /// The perspective's value of the node at `index`, read as a leaf.
    fn leaf_at(&mut self, index: usize) -> Result<Option<f64>, SearchError<P::Error>> {
        let Self {
            nodes,
            runner,
            evaluator,
            perspective,
            ..
        } = self;
        leaf(runner, *evaluator, *perspective, position_of(nodes, index))
    }

    /// The child of `index` PUCT selects, for whichever player acts there.
    fn select(&self, index: usize) -> Option<usize> {
        let node = &self.nodes[index];
        let own = position_of(&self.nodes, index).actor() == self.perspective;
        let parent = if node.visits == 0 {
            0.5
        } else {
            node.value / f64::from(node.visits)
        };
        let parent = if own { parent } else { 1.0 - parent };
        let sqrt_visits = f64::from(node.visits.max(1)).sqrt();
        node.children
            .iter()
            .enumerate()
            .filter(|(_, child)| !child.dead)
            .map(|(position, child)| {
                let mean = if child.visits == 0 {
                    parent - FIRST_PLAY_REDUCTION
                } else {
                    let mean = child.value / f64::from(child.visits);
                    if own { mean } else { 1.0 - mean }
                };
                let bound = mean
                    + EXPLORATION * child.prior * sqrt_visits / (1.0 + f64::from(child.visits));
                (position, bound)
            })
            .max_by(|left, right| left.1.total_cmp(&right.1))
            .map(|(position, _)| position)
    }

    /// One playout: select to a leaf, grow it by one child, value it, and
    /// back the value up through every node and edge on the way. The value
    /// backed up, or `None` when the budget ran out. `root_actions`, when
    /// given, are the only actions the root takes.
    fn playout(
        &mut self,
        root_actions: Option<&[P::Action]>,
    ) -> Result<Option<f64>, SearchError<P::Error>> {
        if self.spent() {
            return Ok(None);
        }
        self.playouts += 1;
        let mut entered = std::mem::take(&mut self.playout_entered);
        let mut edges = std::mem::take(&mut self.playout_edges);
        let mut ancestors = std::mem::take(&mut self.playout_ancestors);
        entered.clear();
        entered.push(0);
        edges.clear();
        ancestors.clear();
        let mut index = 0;
        let value = loop {
            if let Some(fixed) = self.nodes[index].fixed {
                break fixed;
            }
            if !self.hold(index)? {
                self.nodes[index].fixed = Some(0.5);
                break 0.5;
            }
            if let Some(key) = position_of(&self.nodes, index).planning_cycle_key()
                && !ancestors.insert(key)
            {
                break 0.5;
            }
            if edges.len() >= MAX_PATH {
                break self.leaf_at(index)?.unwrap_or(0.5);
            }
            if !self.nodes[index].expanded
                || (!self.nodes[index].complete
                    && widening(self.nodes[index].visits) > self.nodes[index].width)
            {
                let only = root_actions.filter(|_| index == 0);
                self.widen(index, only)?;
            }
            let Some(chosen) = self.select(index) else {
                // Every action refused to replay: read the node as it stands.
                let value = self.leaf_at(index)?.unwrap_or(0.5);
                self.nodes[index].fixed = Some(value);
                break value;
            };
            if let Some(next) = self.nodes[index].children[chosen].node {
                edges.push((index, chosen));
                entered.push(next);
                index = next;
                continue;
            }
            if self.spent() {
                self.playout_entered = entered;
                self.playout_edges = edges;
                self.playout_ancestors = ancestors;
                return Ok(None);
            }
            let action = self.nodes[index].children[chosen].action.clone();
            self.expansions += 1;
            self.runner.stats.nodes += 1;
            if !self.hold(index)? {
                self.nodes[index].fixed = Some(0.5);
                break 0.5;
            }
            let reached = {
                let Self { nodes, runner, .. } = &mut *self;
                runner.expand(position_of(nodes, index), &action)?
            };
            let Some((child, _)) = reached else {
                self.nodes[index].children[chosen].dead = true;
                continue;
            };
            let Some(value) = leaf(&mut self.runner, self.evaluator, self.perspective, &child)?
            else {
                self.playout_entered = entered;
                self.playout_edges = edges;
                self.playout_ancestors = ancestors;
                return Ok(None);
            };
            let terminal = child.terminal_score(self.perspective).is_some();
            self.nodes.push(Node {
                position: None,
                parent: Some((index, chosen)),
                children: Vec::new(),
                expanded: false,
                width: 0,
                complete: false,
                fixed: terminal.then_some(value),
                visits: 0,
                value: 0.0,
                lru_prev: None,
                lru_next: None,
                lru_in: false,
            });
            let created = self.nodes.len() - 1;
            self.keep(created, child);
            self.nodes[index].children[chosen].node = Some(created);
            edges.push((index, chosen));
            entered.push(created);
            break value;
        };
        for &node in &entered {
            self.nodes[node].visits += 1;
            self.nodes[node].value += value;
        }
        for &(parent, chosen) in &edges {
            let child = &mut self.nodes[parent].children[chosen];
            child.visits += 1;
            child.value += value;
        }
        self.playout_entered = entered;
        self.playout_edges = edges;
        self.playout_ancestors = ancestors;
        Ok(Some(value))
    }
}

/// How many decisions a node visited `visits` times lists: a few at first,
/// more as the tree returns to it.
fn widening(visits: u32) -> usize {
    let grown = f64::from(visits).sqrt() * 2.0;
    // Truncating a small positive root is the width wanted.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "small and positive"
    )]
    let grown = grown as usize;
    4 + grown
}

/// The position a node holds; the caller has made sure it holds one.
fn position_of<'n, P: SearchPosition>(nodes: &'n [Node<'_, P>], index: usize) -> &'n P {
    nodes[index]
        .position
        .as_ref()
        .expect("a held position")
        .get()
}

/// How many reached positions a tree holds at once, under
/// `VIZIER_MCTS_CACHE`.
fn cache_capacity() -> usize {
    static CAPACITY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *CAPACITY.get_or_init(|| {
        std::env::var("VIZIER_MCTS_CACHE")
            .ok()
            .and_then(|capacity| capacity.parse().ok())
            .filter(|capacity| *capacity > 0)
            .unwrap_or(256)
    })
}

/// The perspective's value of `position` read as a leaf: a terminal's
/// outcome, or the evaluator's once the exchange under way has played out.
fn leaf<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    runner: &mut Runner<'_, P, E>,
    evaluator: &E,
    perspective: PlayerId,
    position: &P,
) -> Result<Option<f64>, SearchError<P::Error>> {
    if let Some(score) = position.terminal_score(perspective) {
        return Ok(Some(probability(score)));
    }
    if position.requires_horizon_completion() {
        return Ok(runner.quiescence(position)?.map(probability));
    }
    runner.stats.evaluations += 1;
    Ok(Some(probability(position.evaluate(evaluator, perspective))))
}

/// The belief search's report, found by MCTS in each world with
/// `limits_per_world` nodes, root actions restricted to those every world
/// offers. A candidate's score is its mean win probability, as evaluator
/// units, summed over the worlds; the action is the most visited overall.
///
/// # Errors
/// As the belief search.
pub fn belief_mcts<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    limits_per_world: SearchLimits,
) -> Result<BeliefSearchReport<P::Action>, SearchError<P::Error>> {
    super::minimax::validate_limits(limits_per_world)?;
    if !(1..=32).contains(&worlds.len()) {
        return Err(SearchError::InvalidWorldCount);
    }
    let available = common_actions(worlds, perspective, limits_per_world)?;
    let root_actions = available.actions;
    let mut visits = vec![0_u64; root_actions.len()];
    let mut sums = vec![0_i64; root_actions.len()];
    let mut worst = vec![SearchScore::WIN; root_actions.len()];
    let mut best = vec![SearchScore::LOSS; root_actions.len()];
    let mut stats = SearchStats::default();
    let mut interrupted = false;
    let mut deepest = 0_u16;
    for world in worlds {
        let mut tree = Tree::new(Held::Root(world), evaluator, perspective, limits_per_world);
        while tree.playout(Some(&root_actions))?.is_some() {}
        if std::env::var_os("VIZIER_MCTS_TRACE").is_some() {
            eprintln!(
                "MCTS rss {} MB playouts {} tree {} expansions {} runner nodes {} of {}",
                std::fs::read_to_string("/proc/self/statm")
                    .ok()
                    .and_then(|statm| statm.split_whitespace().nth(1)?.parse::<u64>().ok())
                    .map_or(0, |pages| pages * 4 / 1024),
                tree.playouts,
                tree.nodes.len(),
                tree.expansions,
                tree.runner.stats.nodes,
                limits_per_world.max_nodes
            );
        }
        interrupted |= tree.spent();
        for (slot, child) in tree.nodes[0].children.iter().enumerate() {
            let value = if child.visits == 0 {
                SearchScore::LOSS
            } else {
                score(child.value / f64::from(child.visits))
            };
            visits[slot] += u64::from(child.visits);
            sums[slot] += i64::from(value.value());
            worst[slot] = worst[slot].min(value);
            best[slot] = best[slot].max(value);
        }
        deepest = deepest.max(depth_reached(&tree));
        stats.nodes += tree.runner.stats.nodes;
        stats.transitions += tree.runner.stats.transitions;
        stats.evaluations += tree.runner.stats.evaluations;
        stats.rules_work += tree.runner.stats.rules_work;
    }
    let chosen = (0..root_actions.len()).max_by_key(|slot| (visits[*slot], sums[*slot]));
    let candidates = root_actions
        .iter()
        .enumerate()
        .filter(|(slot, _)| visits[*slot] > 0)
        .map(|(slot, action)| BeliefActionValue {
            action: action.clone(),
            score_sum: sums[slot],
            worst: worst[slot],
            best: best[slot],
            proven: false,
        })
        .collect::<Vec<_>>();
    Ok(BeliefSearchReport {
        action: chosen
            .filter(|slot| visits[*slot] > 0)
            .map(|slot| root_actions[slot].clone()),
        candidates,
        completed_depth: deepest,
        samples: worlds.len(),
        interrupted,
        truncated_actions: !available.complete,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats,
    })
}

/// How deep the most visited line from the root goes.
fn depth_reached<P: SearchPosition, E>(tree: &Tree<'_, P, E>) -> u16 {
    let mut depth = 0_u16;
    let mut index = 0;
    while let Some(next) = tree.nodes[index]
        .children
        .iter()
        .filter(|child| child.visits > 0)
        .max_by_key(|child| child.visits)
        .and_then(|child| child.node)
    {
        depth = depth.saturating_add(1);
        index = next;
        if usize::from(depth) >= MAX_PATH {
            break;
        }
    }
    depth
}

/// A root decision of a step search, with the tree the position it reaches
/// grows.
struct RootChild<'a, A, S: SearchPosition, E> {
    decision: A,
    prior: f64,
    visits: u32,
    value: f64,
    tree: Option<Tree<'a, S, E>>,
    dead: bool,
}

/// MCTS whose root takes whole decisions, as a live game dispatches them,
/// and whose tree below each takes single steps: a step-level node lists
/// only its next steps, where listing a node's whole decisions announces
/// each to find its completions and cost a decision tree most of its time.
/// `steps` supplies the game-owned step position a world reached by a decision. Otherwise as [`belief_mcts`].
///
/// # Errors
/// As the belief search.
pub fn belief_mcts_steps<P, S, E>(
    worlds: &[P],
    evaluator: &E,
    perspective: PlayerId,
    limits: SearchLimits,
    steps: impl Fn(&P) -> S,
) -> Result<BeliefSearchReport<P::Action>, SearchError<P::Error>>
where
    P: SearchPosition,
    S: SearchPosition<Observation = P::Observation, Error = P::Error>,
    E: SearchEvaluator<P::Observation>,
{
    super::minimax::validate_limits(limits)?;
    if !(1..=32).contains(&worlds.len()) {
        return Err(SearchError::InvalidWorldCount);
    }
    let available = common_actions(worlds, perspective, limits)?;
    let root_actions = available.actions;
    let weights: Vec<f64> = (0..root_actions.len())
        .map(|rank| {
            1.0 / f64::from(u32::try_from(rank).unwrap_or(u32::MAX))
                .add(1.0)
                .sqrt()
        })
        .collect();
    let total_weight = weights.iter().sum::<f64>().max(f64::MIN_POSITIVE);
    let mut visits = vec![0_u64; root_actions.len()];
    let mut sums = vec![0_i64; root_actions.len()];
    let mut worst = vec![SearchScore::WIN; root_actions.len()];
    let mut best = vec![SearchScore::LOSS; root_actions.len()];
    let mut stats = SearchStats::default();
    let mut interrupted = false;
    let mut deepest = 0_u16;
    for world in worlds {
        let mut children: Vec<RootChild<'_, P::Action, S, E>> = root_actions
            .iter()
            .zip(&weights)
            .map(|(decision, weight)| RootChild {
                decision: decision.clone(),
                prior: weight / total_weight,
                visits: 0,
                value: 0.0,
                tree: None,
                dead: false,
            })
            .collect();
        let mut root_nodes = 0_u64;
        let mut playouts = 0_u64;
        let (mut root_visits, mut root_value) = (0_u32, 0.0_f64);
        loop {
            let used = root_nodes
                + children
                    .iter()
                    .filter_map(|child| child.tree.as_ref())
                    .map(|tree| tree.runner.stats.nodes)
                    .sum::<u64>();
            if used >= limits.max_nodes
                || playouts >= limits.max_nodes
                || limits.deadline.is_some_and(super::Deadline::passed)
            {
                interrupted = true;
                break;
            }
            playouts += 1;
            let parent = if root_visits == 0 {
                0.5
            } else {
                root_value / f64::from(root_visits)
            };
            let sqrt_visits = f64::from(root_visits.max(1)).sqrt();
            let Some(chosen) = children
                .iter()
                .enumerate()
                .filter(|(_, child)| !child.dead)
                .map(|(slot, child)| {
                    let mean = if child.visits == 0 {
                        parent - FIRST_PLAY_REDUCTION
                    } else {
                        child.value / f64::from(child.visits)
                    };
                    let bound = mean
                        + EXPLORATION * child.prior * sqrt_visits / (1.0 + f64::from(child.visits));
                    (slot, bound)
                })
                .max_by(|left, right| left.1.total_cmp(&right.1))
                .map(|(slot, _)| slot)
            else {
                break;
            };
            let value = if let Some(tree) = children[chosen].tree.as_mut() {
                // One budget for every subtree: this one may spend what the
                // others have left.
                let cap = tree.runner.stats.nodes + (limits.max_nodes - used);
                tree.runner.cap_nodes(cap);
                tree.limits.max_nodes = cap;
                let Some(value) = tree.playout(None)? else {
                    interrupted = true;
                    break;
                };
                value
            } else {
                root_nodes += 1;
                let super::SearchTransition::Complete { position, .. } = world
                    .fork_after(&children[chosen].decision, limits.work_per_transition)
                    .map_err(SearchError::Position)?
                else {
                    children[chosen].dead = true;
                    continue;
                };
                let step = steps(&position);
                let terminal = step.terminal_score(perspective).is_some();
                let remaining = SearchLimits {
                    max_nodes: limits.max_nodes - used,
                    ..limits
                };
                let mut tree = Tree::new(Held::Reached(step), evaluator, perspective, remaining);
                let Some(value) = tree.leaf_at(0)? else {
                    interrupted = true;
                    break;
                };
                tree.nodes[0].visits = 1;
                tree.nodes[0].value = value;
                if terminal {
                    tree.nodes[0].fixed = Some(value);
                }
                children[chosen].tree = Some(tree);
                value
            };
            children[chosen].visits += 1;
            children[chosen].value += value;
            root_visits += 1;
            root_value += value;
        }
        for (slot, child) in children.iter().enumerate() {
            let value = if child.visits == 0 {
                SearchScore::LOSS
            } else {
                score(child.value / f64::from(child.visits))
            };
            visits[slot] += u64::from(child.visits);
            sums[slot] += i64::from(value.value());
            worst[slot] = worst[slot].min(value);
            best[slot] = best[slot].max(value);
            if let Some(tree) = &child.tree {
                stats.nodes += tree.runner.stats.nodes;
                stats.transitions += tree.runner.stats.transitions;
                stats.evaluations += tree.runner.stats.evaluations;
                stats.rules_work += tree.runner.stats.rules_work;
            }
        }
        stats.nodes += root_nodes;
        if let Some(tree) = children
            .iter()
            .max_by_key(|child| child.visits)
            .and_then(|child| child.tree.as_ref())
        {
            deepest = deepest.max(depth_reached(tree).saturating_add(1));
        }
    }
    let chosen = (0..root_actions.len()).max_by_key(|slot| (visits[*slot], sums[*slot]));
    let candidates = root_actions
        .iter()
        .enumerate()
        .filter(|(slot, _)| visits[*slot] > 0)
        .map(|(slot, action)| BeliefActionValue {
            action: action.clone(),
            score_sum: sums[slot],
            worst: worst[slot],
            best: best[slot],
            proven: false,
        })
        .collect::<Vec<_>>();
    Ok(BeliefSearchReport {
        action: chosen
            .filter(|slot| visits[*slot] > 0)
            .map(|slot| root_actions[slot].clone()),
        candidates,
        completed_depth: deepest,
        samples: worlds.len(),
        interrupted,
        truncated_actions: !available.complete,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats,
    })
}
