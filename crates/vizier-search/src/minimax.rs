use std::collections::BTreeSet;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use super::table::{Bound, Entry, Table};
use super::{
    Deadline, SearchActions, SearchError, SearchEvaluator, SearchLimits, SearchPosition,
    SearchReport, SearchScore, SearchStats, SearchTransition,
};

// Zero-horizon planning still has a bounded native/WASM call stack. Hitting
// this guard is interruption, never a completed horizon or a rules outcome.
const MAX_SEARCH_PATH: usize = 128;

struct Node<A> {
    score: SearchScore,
    action: Option<A>,
    proven: bool,
}

/// A searched value. A proven value is the exact outcome of a subtree whose
/// every leaf is terminal: a win found by one line, or any value once every
/// legal action was searched and proven. Deeper search cannot change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Value {
    pub score: SearchScore,
    pub proven: bool,
}

pub(super) enum Traversal<T> {
    Complete(T),
    NoProgress,
    Interrupted,
}

pub(super) struct Runner<'a, P: SearchPosition, E> {
    evaluator: &'a E,
    perspective: PlayerId,
    limits: SearchLimits,
    pub(super) stats: SearchStats,
    pub(super) truncated: bool,
    table: Table<P::Action>,
    ancestors: BTreeSet<Hash256>,
    frames: usize,
    /// What each of the root's candidates returned at the depth the search
    /// last completed. See [`SearchReport::root_values`].
    root_values: Vec<(P::Action, SearchScore)>,
    /// How often, weighted by depth, each action was the best of a node:
    /// the actions a sibling position's search found first. Declarations
    /// and passes are enumerated without a position, so nothing else
    /// orders them, and the block that answers one attack most often
    /// answers the next.
    history: std::collections::BTreeMap<P::Action, u64>,
}

/// Iterative-deepening alpha-beta over one independently sampled world.
/// Planning does not consume the semantic horizon, but does consume nodes and
/// rules work. Certified planning cycles are excluded from the bot policy;
/// they are never treated as terminal game outcomes.
///
/// # Errors
/// Rejects invalid budgets, broken adapter bounds, absent legal actions at a
/// nonterminal position, and production-engine errors.
pub fn minimax<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    root: &P,
    evaluator: &E,
    perspective: PlayerId,
    limits: SearchLimits,
) -> Result<SearchReport<P::Action>, SearchError<P::Error>> {
    validate_limits(limits)?;
    crate::search_profile::begin_search();
    let _activity = crate::search_profile::activity("search");
    if let Some(score) = root.terminal_score(perspective) {
        return Ok(SearchReport {
            action: None,
            score: Some(score),
            completed_depth: 0,
            interrupted: false,
            truncated_actions: false,
            no_progress: false,
            root_values: Vec::new(),
            partial_action: None,
            stats: SearchStats::default(),
        });
    }
    let initial = actions(root, limits.actions_per_node)?;
    let mut report = SearchReport {
        action: None,
        score: None,
        completed_depth: 0,
        interrupted: false,
        truncated_actions: !initial.complete,
        no_progress: false,
        root_values: Vec::new(),
        partial_action: None,
        stats: SearchStats::default(),
    };
    let mut runner = Runner::<P, E>::new(evaluator, perspective, limits);
    runner.truncated = !initial.complete;
    for depth in 1..=limits.max_depth {
        match runner.visit(root, depth, SearchScore::LOSS, SearchScore::WIN)? {
            Traversal::Complete(node) => {
                report.action = node.action;
                report.score = Some(node.score);
                report.completed_depth = depth;
                report.root_values.clone_from(&runner.root_values);
            }
            Traversal::Interrupted => {
                report.interrupted = true;
                // The first ply did not finish, so there is no completed
                // answer; but the candidates it did reach carry real one-ply
                // values, and the best of them is a far better move than the
                // first one enumerated. The best of them is exact, because it
                // is the one that raised alpha.
                if report.completed_depth == 0 {
                    // The first of equal maxima, which is how the search
                    // itself breaks a tie.
                    let mut best: Option<&(P::Action, SearchScore)> = None;
                    for entry in &runner.root_values {
                        if best.is_none_or(|(_, score)| entry.1 > *score) {
                            best = Some(entry);
                        }
                    }
                    report.partial_action = best.map(|(action, _)| action.clone());
                }
                break;
            }
            Traversal::NoProgress => {
                report.action = None;
                report.score = None;
                report.completed_depth = 0;
                report.no_progress = true;
                break;
            }
        }
    }
    report.stats = runner.stats;
    report.truncated_actions = runner.truncated;
    Ok(report)
}

impl<P: SearchPosition, E: SearchEvaluator<P::Observation>> Runner<'_, P, E> {
    pub(super) const fn perspective(&self) -> PlayerId {
        self.perspective
    }

    pub(super) const fn limits(&self) -> SearchLimits {
        self.limits
    }

    /// Reserve an equal share of remaining work for each unvisited root at the
    /// first horizon. Unused work remains available to later root candidates.
    pub(super) fn reserve_root_budget(&mut self, remaining_roots: usize) -> SearchLimits {
        let previous = self.limits;
        let divisor = u64::try_from(remaining_roots).expect("bounded nonempty root domain");
        self.limits.max_nodes =
            self.stats.nodes + (previous.max_nodes - self.stats.nodes) / divisor;
        self.limits.max_rules_work =
            self.stats.rules_work + (previous.max_rules_work - self.stats.rules_work) / divisor;
        previous
    }

    pub(super) fn restore_root_budget(&mut self, limits: SearchLimits) {
        self.limits = limits;
    }

    /// Joint nodes use the same per-world budgets and ancestor context, but
    /// never read or write a single-world transposition value for their score.
    pub(super) fn enter_joint(
        &mut self,
        position: &P,
        count_node: bool,
    ) -> Traversal<Option<Hash256>> {
        if self.frames >= MAX_SEARCH_PATH
            || (count_node && self.stats.nodes >= self.limits.max_nodes)
            || self.limits.deadline.is_some_and(Deadline::passed)
        {
            return Traversal::Interrupted;
        }
        self.stats.nodes += u64::from(count_node);
        let key = position.planning_cycle_key();
        if let Some(key) = key
            && !self.ancestors.insert(key)
        {
            self.stats.cycle_exclusions += 1;
            return Traversal::NoProgress;
        }
        self.frames += 1;
        Traversal::Complete(key)
    }

    pub(super) fn leave_joint(&mut self, key: Option<Hash256>) {
        self.frames -= 1;
        if let Some(key) = key {
            self.ancestors.remove(&key);
        }
    }

    pub(super) fn committed_value(
        &mut self,
        position: &P,
        depth: u16,
    ) -> Result<Traversal<Value>, SearchError<P::Error>> {
        Ok(
            match self.visit(position, depth, SearchScore::LOSS, SearchScore::WIN)? {
                Traversal::Complete(node) => Traversal::Complete(node.value()),
                Traversal::NoProgress => Traversal::NoProgress,
                Traversal::Interrupted => Traversal::Interrupted,
            },
        )
    }

    pub(super) fn new(
        evaluator: &E,
        perspective: PlayerId,
        limits: SearchLimits,
    ) -> Runner<'_, P, E> {
        Runner {
            evaluator,
            perspective,
            limits,
            stats: SearchStats::default(),
            truncated: false,
            table: Table::new(limits.table_entries),
            ancestors: BTreeSet::new(),
            frames: 0,
            root_values: Vec::new(),
            history: std::collections::BTreeMap::new(),
        }
    }

    /// Positions this search's root was reached through, such as a stable
    /// decision and the announcement steps replayed since. Returning to one
    /// is a planning cycle, not progress.
    /// The value of `position` once the exchange under way has played out,
    /// as a leaf at the horizon is read: `None` when the budget ran out or
    /// every continuation closed a planning cycle.
    ///
    /// # Errors
    /// As the search.
    pub(super) fn quiescence(
        &mut self,
        position: &P,
    ) -> Result<Option<SearchScore>, SearchError<P::Error>> {
        Ok(
            match self.visit(position, 0, SearchScore::LOSS, SearchScore::WIN)? {
                Traversal::Complete(node) => Some(node.score),
                Traversal::NoProgress | Traversal::Interrupted => None,
            },
        )
    }

    /// Caps the nodes this runner may count in all, for a caller that
    /// shares one budget among several runners.
    pub(super) fn cap_nodes(&mut self, max_nodes: u64) {
        self.limits.max_nodes = max_nodes;
    }

    pub(super) fn remember(&mut self, history: &[Hash256]) {
        self.ancestors.extend(history.iter().copied());
    }

    pub(super) fn action_value(
        &mut self,
        root: &P,
        action: &P::Action,
        depth: u16,
    ) -> Result<Traversal<Value>, SearchError<P::Error>> {
        // Ensemble search expands each root action directly. Its settled root
        // must be an ancestor too, including Cast -> staged payment -> Cancel.
        let key = root.planning_cycle_key();
        if let Some(key) = key {
            self.ancestors.insert(key);
        }
        self.frames += 1;
        let result = self.action_value_inner(root, action, depth);
        self.frames -= 1;
        if let Some(key) = key {
            self.ancestors.remove(&key);
        }
        result
    }

    fn action_value_inner(
        &mut self,
        root: &P,
        action: &P::Action,
        depth: u16,
    ) -> Result<Traversal<Value>, SearchError<P::Error>> {
        let Some((child, cost)) = self.expand(root, action)? else {
            return Ok(Traversal::Interrupted);
        };
        Ok(
            match self.visit(
                &child,
                depth.saturating_sub(cost),
                SearchScore::LOSS,
                SearchScore::WIN,
            )? {
                Traversal::Complete(node) => Traversal::Complete(node.value()),
                Traversal::NoProgress => Traversal::NoProgress,
                Traversal::Interrupted => Traversal::Interrupted,
            },
        )
    }

    fn visit(
        &mut self,
        position: &P,
        depth: u16,
        alpha: SearchScore,
        beta: SearchScore,
    ) -> Result<Traversal<Node<P::Action>>, SearchError<P::Error>> {
        if self.stats.nodes >= self.limits.max_nodes
            || self.frames >= MAX_SEARCH_PATH
            || self.limits.deadline.is_some_and(Deadline::passed)
        {
            return Ok(Traversal::Interrupted);
        }
        self.stats.nodes += 1;
        crate::search_profile::count("node");
        if let Some(score) = position.terminal_score(self.perspective) {
            return Ok(Traversal::Complete(Node {
                score: score.at_distance(self.frames),
                action: None,
                proven: true,
            }));
        }
        let cycle_key = position.planning_cycle_key();
        if let Some(key) = cycle_key
            && !self.ancestors.insert(key)
        {
            self.stats.cycle_exclusions += 1;
            return Ok(Traversal::NoProgress);
        }
        self.frames += 1;
        let result = if depth == 0 && !position.requires_horizon_completion() {
            self.stats.evaluations += 1;
            let _activity = crate::search_profile::activity("evaluate");
            crate::search_profile::count("evaluation");
            Ok(Traversal::Complete(Node {
                score: position.evaluate(self.evaluator, self.perspective),
                action: None,
                proven: false,
            }))
        } else {
            self.search_node(position, depth, alpha, beta)
        };
        self.frames -= 1;
        if let Some(key) = cycle_key {
            self.ancestors.remove(&key);
        }
        result
    }

    fn search_node(
        &mut self,
        position: &P,
        depth: u16,
        mut alpha: SearchScore,
        mut beta: SearchScore,
    ) -> Result<Traversal<Node<P::Action>>, SearchError<P::Error>> {
        // Past the horizon a position with one continuation, such as a pass
        // no one may answer with an announcement, is worth what that
        // continuation is: it goes straight on, without the key and table
        // traffic that cost a quarter of a node and that a single child
        // gives nothing to.
        let mut horizon_actions = None;
        if depth == 0 && forced_continuations() {
            if let Some(passed) = self.pass_through(position)? {
                return Ok(match passed {
                    Some(child) => match self.visit(&child, 0, alpha, beta)? {
                        Traversal::Complete(value) => Traversal::Complete(Node {
                            score: value.score,
                            action: None,
                            proven: value.proven,
                        }),
                        Traversal::NoProgress => Traversal::NoProgress,
                        Traversal::Interrupted => Traversal::Interrupted,
                    },
                    None => Traversal::Interrupted,
                });
            }
            let available = quiescent_actions(position, self.limits.actions_per_node)?;
            if let ([action], true) = (available.actions.as_slice(), available.complete) {
                let Some((child, _)) = self.expand(position, action)? else {
                    return Ok(Traversal::Interrupted);
                };
                count_edge(position, action, position.actor() == self.perspective, true);
                return Ok(match self.visit(&child, 0, alpha, beta)? {
                    Traversal::Complete(value) => Traversal::Complete(Node {
                        score: value.score,
                        action: Some(action.clone()),
                        proven: value.proven,
                    }),
                    Traversal::NoProgress => Traversal::NoProgress,
                    Traversal::Interrupted => Traversal::Interrupted,
                });
            }
            horizon_actions = Some(available);
        }
        let key = self.table_key(position);
        let (original_alpha, original_beta) = (alpha, beta);
        // The table keeps a decided score's distance from the node it was
        // filed under, which every path to the node shares.
        let cached = self.table.get(key).cloned().map(|entry| Entry {
            score: entry.score.at_distance(self.frames),
            ..entry
        });
        if let Some(entry) = &cached
            && (entry.proven || entry.depth >= depth)
        {
            // A proven value holds at any horizon; a heuristic one from a
            // horizon at least as deep is at least as good as searching again.
            self.stats.cache_hits += 1;
            if entry.proven {
                return Ok(Traversal::Complete(Node {
                    score: entry.score,
                    action: entry.best.clone(),
                    proven: true,
                }));
            }
            match entry.bound {
                Bound::Exact => {
                    return Ok(Traversal::Complete(Node {
                        score: entry.score,
                        action: entry.best.clone(),
                        proven: false,
                    }));
                }
                Bound::Lower => alpha = alpha.max(entry.score),
                Bound::Upper => beta = beta.min(entry.score),
            }
            if alpha >= beta {
                return Ok(Traversal::Complete(Node {
                    score: entry.score,
                    action: entry.best.clone(),
                    proven: false,
                }));
            }
        }
        // At the horizon only the exchange in progress is followed: nothing
        // new is announced, and the position is evaluated once it is quiet.
        // The root is the only frame whose candidates are worth keeping: they
        // are what a leaf value has to order, and the search computes them
        // and throws them away. One depth's values replace the last.
        let at_root = self.frames == 1;
        if at_root {
            self.root_values.clear();
        }
        let mut available = if let Some(available) = horizon_actions {
            available
        } else if depth == 0 {
            quiescent_actions(position, self.limits.actions_per_node)?
        } else {
            actions(position, self.limits.actions_per_node)?
        };
        self.truncated |= !available.complete;
        let ordered = history_ordering() && !self.history.is_empty();
        if ordered {
            available.actions.sort_by_cached_key(|action| {
                std::cmp::Reverse(self.history.get(action).copied().unwrap_or(0))
            });
        }
        if let Some(best) = cached.and_then(|entry| entry.best)
            && let Some(index) = available.actions.iter().position(|action| *action == best)
        {
            if ordered {
                available.actions[..=index].rotate_right(1);
            } else {
                available.actions.swap(0, index);
            }
        }
        // Past the horizon the exchange under way is played out along its
        // likeliest lines only. Every block of every attack at the horizon
        // made each iteration as wide as the whole combat; the blocks one
        // ply inside it are still searched in full.
        if depth == 0
            && let Some(width) = quiet_width()
            && available.actions.len() > width
        {
            available.actions.truncate(width);
            available.complete = false;
            self.truncated = true;
        }
        let maximizing = position.actor() == self.perspective;
        let mut node = Node {
            score: if maximizing {
                SearchScore::LOSS
            } else {
                SearchScore::WIN
            },
            action: None,
            proven: false,
        };
        // Every legal action searched to a proven value, with no cutoff: the
        // node's value is then exact whatever it is.
        let mut exhausted = available.complete;
        let mut tried = 0_u64;
        for action in available.actions {
            tried += 1;
            let Some((child, cost)) = self.expand(position, &action)? else {
                return Ok(Traversal::Interrupted);
            };
            count_edge(position, &action, maximizing, depth == 0);
            let value = match self.visit(&child, depth.saturating_sub(cost), alpha, beta)? {
                Traversal::Complete(value) => value,
                Traversal::NoProgress => {
                    exhausted = false;
                    continue;
                }
                Traversal::Interrupted => return Ok(Traversal::Interrupted),
            };
            if at_root {
                self.root_values.push((action.clone(), value.score));
            }
            if node.action.is_none()
                || (maximizing && value.score > node.score)
                || (!maximizing && value.score < node.score)
            {
                node.score = value.score;
                node.action = Some(action);
                node.proven = value.proven;
            }
            exhausted &= value.proven;
            if maximizing {
                alpha = alpha.max(node.score);
            } else {
                beta = beta.min(node.score);
            }
            if alpha >= beta {
                self.stats.cutoffs += 1;
                crate::profile::record_cutoff(tried);
                exhausted = false;
                break;
            }
        }
        node.proven = node.proven
            && (if maximizing {
                node.score.is_win()
            } else {
                node.score.is_loss()
            } || exhausted);
        if node.action.is_none() {
            // Only an exhausted selected domain proves a policy deadend. Rules
            // omissions remain reported; a genuinely bounded prefix is unknown.
            return Ok(if available.enumeration_complete {
                Traversal::NoProgress
            } else {
                Traversal::Interrupted
            });
        }
        if history_ordering()
            && let Some(action) = &node.action
        {
            *self.history.entry(action.clone()).or_default() +=
                u64::from(depth) * u64::from(depth) + 1;
        }
        let bound = if node.score <= original_alpha {
            Bound::Upper
        } else if node.score >= original_beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.table.insert(Entry {
            key,
            depth,
            score: node.score.relative_to(self.frames),
            bound,
            proven: node.proven,
            best: node.action.clone(),
        });
        Ok(Traversal::Complete(node))
    }

    fn table_key(&self, position: &P) -> Hash256 {
        let activity = crate::search_profile::activity("key");
        let key = position.fast_transposition_key();
        drop(activity);
        crate::search_profile::repeated(
            "table key",
            ("table key repeated in search", "table key repeated in game"),
            key,
        );
        // The same position without the hypothesis's identity or the handles
        // its root bound: what a memo keyed across roots could read back.
        if crate::search_profile::counting() {
            crate::search_profile::count("proof key");
            crate::search_profile::repeated(
                "proof key",
                ("proof key repeated in search", "proof key repeated in game"),
                position.proof_key(),
            );
        }
        if self.ancestors.is_empty() {
            return key;
        }
        // Excluded planning edges depend on ancestors. A value from another
        // ancestor set cannot be reused as an exact value or alpha/beta bound.
        let mut hash = CanonicalHasher::new(b"vizier-search-planning-context-v1");
        hash.hash(key);
        hash.u64(self.ancestors.len() as u64);
        for ancestor in &self.ancestors {
            hash.hash(*ancestor);
        }
        hash.finish()
    }

    /// The position `position` passes through to past the horizon, when a
    /// priority window is open there: `Some(None)` when the rules work ran
    /// out on the way or production refused a pass.
    #[allow(
        clippy::option_option,
        reason = "none to pass through, and passed through to nothing, are distinct"
    )]
    fn pass_through(&mut self, position: &P) -> Result<Option<Option<P>>, SearchError<P::Error>> {
        let remaining = self.limits.max_rules_work - self.stats.rules_work;
        let budget = u32::try_from(remaining.min(u64::from(self.limits.work_per_transition)))
            .expect("bounded rules work");
        if budget == 0 {
            return Ok(Some(None));
        }
        let Some(result) = position
            .pass_through(budget)
            .map_err(SearchError::Position)?
        else {
            return Ok(None);
        };
        self.stats.transitions += 1;
        let (child, work) = match result {
            SearchTransition::Complete {
                position,
                work_used,
                ..
            } => (Some(position), work_used),
            SearchTransition::WorkLimit { work_used } => (None, work_used),
            SearchTransition::Illegal { work_used } => {
                self.truncated = true;
                (None, work_used)
            }
        };
        if work > budget {
            return Err(SearchError::WorkLimitViolation);
        }
        self.stats.rules_work += u64::from(work);
        count_label(position.actor() == self.perspective, "Pass through", true);
        Ok(Some(child))
    }

    pub(super) fn expand(
        &mut self,
        position: &P,
        action: &P::Action,
    ) -> Result<Option<(P, u16)>, SearchError<P::Error>> {
        let _span = crate::profile::span("expand");
        let remaining = self.limits.max_rules_work - self.stats.rules_work;
        let budget = u32::try_from(remaining.min(u64::from(self.limits.work_per_transition)))
            .expect("bounded rules work");
        if budget == 0 {
            return Ok(None);
        }
        let result = position
            .fork_after(action, budget)
            .map_err(SearchError::Position)?;
        self.stats.transitions += 1;
        let (position, work) = match result {
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            } => {
                if horizon_cost > 1 {
                    return Err(SearchError::HorizonCostViolation);
                }
                self.stats.planning_steps += u64::from(horizon_cost == 0);
                (Some((position, horizon_cost)), work_used)
            }
            SearchTransition::WorkLimit { work_used } => (None, work_used),
            // One edge the enumeration offered and production refused. The
            // action set is therefore not the whole of what is legal, which
            // is exactly what the truncation flag says, and the rest of the
            // position is still searchable.
            SearchTransition::Illegal { work_used } => {
                self.truncated = true;
                (None, work_used)
            }
        };
        if work > budget {
            return Err(SearchError::WorkLimitViolation);
        }
        self.stats.rules_work += u64::from(work);
        Ok(position)
    }
}

impl<A> Node<A> {
    const fn value(&self) -> Value {
        Value {
            score: self.score,
            proven: self.proven,
        }
    }
}

pub(super) fn actions<P: SearchPosition>(
    position: &P,
    limit: usize,
) -> Result<SearchActions<P::Action>, SearchError<P::Error>> {
    let actions = position
        .legal_actions(limit)
        .map_err(SearchError::Position)?;
    validate_actions(actions, limit)
}

/// How many quiet moves a search plays out past its horizon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuietWidth {
    /// As `VIZIER_QUIET_WIDTH` says, or all of them.
    Default,
    /// All of them.
    All,
    /// The first this many, in the search's order.
    First(usize),
}

thread_local! {
    static QUIET_WIDTH: std::cell::Cell<QuietWidth> =
        const { std::cell::Cell::new(QuietWidth::Default) };
}

/// Sets how many quiet moves this thread's searches play out past their
/// horizon. A harness comparing two settings sets it for each seat's search.
pub fn set_quiet_width(width: QuietWidth) {
    QUIET_WIDTH.set(width);
}

/// How many quiet moves a position past the horizon plays out, if not all.
fn quiet_width() -> Option<usize> {
    static WIDTH: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    match QUIET_WIDTH.get() {
        QuietWidth::All => None,
        QuietWidth::First(width) => Some(width),
        QuietWidth::Default => *WIDTH.get_or_init(|| {
            std::env::var("VIZIER_QUIET_WIDTH")
                .ok()
                .and_then(|width| width.parse().ok())
                .filter(|width| *width > 0)
        }),
    }
}

/// Whether a node's actions are ordered by how often each was best
/// elsewhere in the search, as they are unless `VIZIER_NO_HISTORY` measures
/// without.
fn history_ordering() -> bool {
    static HISTORY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HISTORY.get_or_init(|| std::env::var_os("VIZIER_NO_HISTORY").is_none())
}

thread_local! {
    static FORCED_CONTINUATIONS: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Sets whether this thread's searches go straight through a horizon
/// position with one continuation and pass through its priority windows:
/// `Some` as said, `None` the default. A harness comparing the two sets it
/// for each seat's search.
pub fn set_forced_continuations(forced: Option<bool>) {
    FORCED_CONTINUATIONS.set(forced);
}

/// Whether a horizon position with one continuation goes straight on: as
/// this thread was told, or unless `VIZIER_NO_FORCED_CONTINUATIONS`
/// measures without.
fn forced_continuations() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    FORCED_CONTINUATIONS.get().unwrap_or_else(|| {
        *FORCED.get_or_init(|| std::env::var_os("VIZIER_NO_FORCED_CONTINUATIONS").is_none())
    })
}

thread_local! {
    static CENSUS: std::cell::RefCell<std::collections::BTreeMap<String, u64>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Whether searches count the nodes each kind of decision reaches, as
/// `VIZIER_EDGE_CENSUS` asks: a diagnostic of where a budget goes.
fn census_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VIZIER_EDGE_CENSUS").is_some())
}

/// Counts the node `action` reached from `position`, by the side deciding
/// and whether the search was past its horizon, when a census is on.
pub(super) fn count_edge<P: SearchPosition>(
    position: &P,
    action: &P::Action,
    maximizing: bool,
    horizon: bool,
) {
    if !census_enabled() {
        return;
    }
    if let Some(label) = position.census_label(action) {
        count_label(maximizing, &label, horizon);
    }
}

fn count_label(maximizing: bool, label: &str, horizon: bool) {
    if !census_enabled() {
        return;
    }
    let side = if maximizing { "me" } else { "them" };
    let horizon = if horizon { " (horizon)" } else { "" };
    CENSUS.with_borrow_mut(|census| {
        *census
            .entry(format!("{side}: {label}{horizon}"))
            .or_default() += 1;
    });
}

/// The nodes this thread's searches reached by each kind of decision since
/// the last call, when `VIZIER_EDGE_CENSUS` is set; empty otherwise.
#[must_use]
pub fn take_edge_census() -> std::collections::BTreeMap<String, u64> {
    CENSUS.take()
}

/// The horizon's actions: the tactical continuations of the exchange in
/// progress. A position offering none of those keeps every legal action.
fn quiescent_actions<P: SearchPosition>(
    position: &P,
    limit: usize,
) -> Result<SearchActions<P::Action>, SearchError<P::Error>> {
    let actions = position
        .quiescent_actions(limit)
        .map_err(SearchError::Position)?;
    if actions.actions.is_empty() {
        return self::actions(position, limit);
    }
    validate_actions(actions, limit)
}

fn validate_actions<A, E>(
    actions: SearchActions<A>,
    limit: usize,
) -> Result<SearchActions<A>, SearchError<E>> {
    if actions.complete && !actions.enumeration_complete {
        return Err(SearchError::ActionCoverageViolation);
    }
    if actions.actions.is_empty() {
        return Err(SearchError::NoLegalActions);
    }
    if actions.actions.len() > limit {
        return Err(SearchError::ActionLimitViolation);
    }
    Ok(actions)
}

pub(super) fn validate_limits<E>(limits: SearchLimits) -> Result<(), SearchError<E>> {
    if !(1..=64).contains(&limits.max_depth)
        || !(1..=10_000_000).contains(&limits.max_nodes)
        || limits.max_rules_work == 0
        || limits.work_per_transition == 0
        || !(1..=1024).contains(&limits.actions_per_node)
        || limits.table_entries > 65_536
    {
        return Err(SearchError::InvalidLimits);
    }
    Ok(())
}
