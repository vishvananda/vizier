//! Bounded, game-neutral search over game-owned positions and observations.

mod ensemble;
mod joint_planning;
pub mod linear;
mod mcts;
mod minimax;
pub mod profile;
mod proof;
pub mod search_profile;
mod table;

pub use ensemble::{
    BeliefActionValue, BeliefSearchReport, belief_minimax, belief_minimax_after,
    static_belief_choice,
};
pub use mcts::{belief_mcts, belief_mcts_steps, mcts_steps_selected, set_mcts};
pub use minimax::{
    QuietWidth, minimax, set_forced_continuations, set_quiet_width, take_edge_census,
};
pub use proof::{ProofLimits, ProofReport, ProofTable, ProofValue, prove, prove_with_table};
use vizier_core::{Hash256, PlayerId};

/// Heuristic points a lead is worth for a three-in-four chance to win, on
/// [`SearchScore::calibrated`]'s scale. A logistic link fitted to the
/// material evaluator's backed-up scores put one logit at 636 points on one
/// corpus and 2,342 on a later one; this sits near the later fit.
pub const PROBABILITY_UNITS: i64 = 2_500;

/// A bounded value from one fixed player's perspective; larger is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SearchScore(i32);

impl SearchScore {
    pub const WIN: Self = Self(1_000_000);
    pub const LOSS: Self = Self(-1_000_000);
    pub const DRAW: Self = Self(0);
    /// How far from [`Self::WIN`] and [`Self::LOSS`] a search reached score
    /// still names a decided game: a win or a loss that many plies on. No
    /// heuristic value enters this band.
    pub const DECIDED_BAND: i32 = 10_000;

    #[must_use]
    pub fn heuristic(value: i32) -> Self {
        Self(value.clamp(
            Self::LOSS.0 + Self::DECIDED_BAND,
            Self::WIN.0 - Self::DECIDED_BAND,
        ))
    }

    /// A score read back as it was written, a decided game's distance
    /// included.
    #[must_use]
    pub fn from_value(value: i32) -> Self {
        Self(value.clamp(Self::LOSS.0, Self::WIN.0))
    }

    /// A terminal score reached `plies` from the search's root: a win less
    /// the plies to it and a loss plus them, so a search prefers the nearer
    /// win and the further loss. A loss in every line is still a loss, but
    /// one that gives the opponent more chances to go wrong.
    #[must_use]
    pub fn at_distance(self, plies: usize) -> Self {
        let plies = i32::try_from(plies)
            .unwrap_or(i32::MAX)
            .min(Self::DECIDED_BAND - 1);
        if self.is_win() {
            Self(self.0 - plies)
        } else if self.is_loss() {
            Self(self.0 + plies)
        } else {
            self
        }
    }

    /// A decided score as the node `plies` from the root sees it, distance
    /// counted from that node: what a table that serves every path keeps.
    #[must_use]
    pub fn relative_to(self, plies: usize) -> Self {
        let plies = i32::try_from(plies).unwrap_or(i32::MAX);
        if self.is_win() {
            Self(self.0.saturating_add(plies).min(Self::WIN.0))
        } else if self.is_loss() {
            Self(self.0.saturating_sub(plies).max(Self::LOSS.0))
        } else {
            self
        }
    }

    /// This score on a win-probability scale, for adding values across
    /// worlds: a decided game keeps its distance, and a heuristic value `v`
    /// becomes `(WIN − band) · v / (u + |v|)`, so a lead of
    /// [`PROBABILITY_UNITS`] points counts as a three-in-four chance to win
    /// and no lead counts as more than a decided game. A mean of raw values
    /// let one world's loss outweigh any lead in every other; a mean of
    /// these weighs each world's outcome as a chance. Integer arithmetic,
    /// so native and WASM searches agree to the bit.
    #[must_use]
    pub fn calibrated(self) -> Self {
        if self.is_win() || self.is_loss() {
            return self;
        }
        let value = i64::from(self.0);
        let span = i64::from(Self::WIN.0 - Self::DECIDED_BAND);
        let scaled = span * value / (PROBABILITY_UNITS + value.abs());
        // |scaled| < span, which is an i32.
        Self(i32::try_from(scaled).unwrap_or(0))
    }

    /// Whether this score names a won game, at any distance.
    #[must_use]
    pub const fn is_win(self) -> bool {
        self.0 > Self::WIN.0 - Self::DECIDED_BAND
    }

    /// Whether this score names a lost game, at any distance.
    #[must_use]
    pub const fn is_loss(self) -> bool {
        self.0 < Self::LOSS.0 + Self::DECIDED_BAND
    }

    #[must_use]
    pub const fn value(self) -> i32 {
        self.0
    }
}

/// Deterministic producer ordering breaks ties; partial action sets are explicit.
pub struct SearchActions<A> {
    pub actions: Vec<A>,
    /// Full-choice coverage. True requires `enumeration_complete` as well.
    pub complete: bool,
    /// All choices in this selected API/policy domain were enumerated before
    /// bounds. May be true for an intentionally restricted, incomplete policy.
    /// Never certifies full-game completeness or forced play. A bounded prefix
    /// must remain false even if every retained choice was subsequently explored.
    pub enumeration_complete: bool,
}

/// Number of actions offered up to the requested limit, including the
/// retained prefix, and the additional actions in producer order.
pub type SearchActionTail<A> = (usize, SearchActions<A>);

pub enum SearchTransition<P> {
    Complete {
        position: P,
        work_used: u32,
        /// Zero for reversible planning and for a pass that only hands
        /// priority over, one for progress. Joint ensemble planning requires
        /// every sampled world to agree on whether a step is planning.
        horizon_cost: u16,
    },
    WorkLimit {
        work_used: u32,
    },
    /// The action the enumeration proposed is not legal here after all.
    ///
    /// An enumeration proposes and production decides, and the two can
    /// disagree: an X spell may offer a value of X that leaves its targeting
    /// with nothing legal to choose, which only the announcement discovers.
    /// That is one edge missing, not a position the search cannot read, so
    /// it is part of the transition vocabulary rather than an error -- a
    /// refusal used to abort the whole search from the root down.
    Illegal {
        work_used: u32,
    },
}

/// Rules ownership stays in the production position adapter. Implementations
/// must preserve the parent, bound expansion work, and return only legal actions.
pub trait SearchPosition: Sized {
    type Action: Clone + Ord;
    type Observation;
    type Error;

    fn actor(&self) -> PlayerId;
    /// Prefer retaining a decision when completed search gives exactly the
    /// same value. This orders ties only; it never removes a legal action.
    fn action_commitment(&self, _action: &Self::Action) -> u8 {
        0
    }
    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore>;
    fn observe(&self, viewer: PlayerId) -> Self::Observation;
    /// The leaf value `evaluator` gives this position for `perspective`.
    fn evaluate<E: SearchEvaluator<Self::Observation> + ?Sized>(
        &self,
        evaluator: &E,
        perspective: PlayerId,
    ) -> SearchScore {
        evaluator.evaluate(&self.observe(perspective), perspective)
    }

    /// Includes all hypothesis-local facts that affect future rules execution.
    /// It must never be supplied from the authoritative game's private hash.
    fn transposition_key(&self) -> Hash256;

    /// Fast transposition key for a single search's in-memory table, where
    /// cross-search canonical memo identity is not required. Defaults to
    /// [`Self::transposition_key`].
    fn fast_transposition_key(&self) -> Hash256 {
        self.transposition_key()
    }

    /// Future belief/MCTS policies may group worlds with the same actor view.
    fn information_key(&self, viewer: PlayerId) -> Hash256;

    /// The key a proof remembers a position by: what the position is worth
    /// depends on the rules state and the hypothesis's terms alone, so a
    /// position may drop from this key what only labels it, and a table
    /// keyed by it serves one search after another.
    fn proof_key(&self) -> Hash256 {
        self.transposition_key()
    }

    /// Opt-in certificate for exact private rules equivalence at a settled
    /// planning boundary. This must never be an observation-only key.
    /// Repeated keys on one search path exclude that planning continuation.
    fn planning_cycle_key(&self) -> Option<Hash256> {
        None
    }

    /// Unfinished planning or a tactical exchange must finish before a horizon
    /// leaf can be evaluated. Completion still consumes bounded nodes/work.
    fn requires_horizon_completion(&self) -> bool {
        false
    }

    /// Past a horizon, the position reached by passing every priority
    /// window until the exchange under way settles or something other than
    /// priority is asked: one edge for what would be a node a pass. `None`
    /// where no priority window is open here, or the position cannot say.
    ///
    /// # Errors
    /// As [`Self::fork_after`].
    fn pass_through(
        &self,
        _work_budget: u32,
    ) -> Result<Option<SearchTransition<Self>>, Self::Error> {
        Ok(None)
    }

    /// What kind of decision `action` is, for a census of what a search
    /// spends its nodes on; `None` where the position does not say.
    fn census_label(&self, _action: &Self::Action) -> Option<String> {
        None
    }

    /// # Errors
    /// Reports a rules/coverage failure, rather than inventing a pass action.
    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error>;

    /// Prefix-preserving tail of [`Self::legal_actions`] when the caller
    /// already retains the first `already` actions from an earlier call on
    /// this position and only needs the new part of the bounded list.
    /// Returns `Ok(None)` when the position cannot guarantee strict prefix
    /// stability or does not implement fast tail slicing.
    ///
    /// # Errors
    /// As [`Self::legal_actions`].
    fn legal_actions_after(
        &self,
        _already: usize,
        _limit: usize,
    ) -> Result<Option<SearchActionTail<Self::Action>>, Self::Error> {
        Ok(None)
    }

    /// The actions a horizon completion may take: the continuations of the
    /// exchange in progress, such as passing, blocking and answering what the
    /// rules ask, never a new announcement. Every legal action by default.
    ///
    /// # Errors
    /// As [`Self::legal_actions`].
    fn quiescent_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.legal_actions(limit)
    }

    /// # Errors
    /// Reports invalid actions or engine faults. A work limit is a resumable
    /// rules boundary, not a completed successor eligible for evaluation.
    fn fork_after(
        &self,
        action: &Self::Action,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, Self::Error>;

    /// A witness of `player`'s resource loops: a key of everything but the
    /// player's resource quantities, and those quantities in a stable kind
    /// order. Equal keys must imply the same kind order and count. Two positions
    /// on one line of the player's own decisions with equal keys and a pool
    /// that only grew show a loop the player can
    /// repeat for any amount of the kinds that grew. `None` where the
    /// position cannot certify repeatable resource growth.
    fn resource_loop_witness(&self, _player: PlayerId) -> Option<(Hash256, Vec<u32>)> {
        None
    }

    /// The loop step the decision that reached this position was, when it
    /// took a step a resource loop could consist of: an identity the
    /// position can recognize again. `None` for any other decision.
    fn arrival(&self) -> Option<(u64, u32)> {
        None
    }

    /// The loop step `action` would be from here, as [`Self::arrival`]
    /// names it at the position it reaches.
    fn loop_step_of(&self, _action: &Self::Action) -> Option<(u64, u32)> {
        None
    }

    /// This position under the assumption that `player` can produce any
    /// amount of the resource kinds named by their witness indices in `kinds`, the
    /// loop `loop_steps` names having made them; `None` when the position
    /// already assumes them or cannot assume.
    fn assume_unbounded_resources(
        &self,
        _player: PlayerId,
        _kinds: &[usize],
        _loop_steps: &[(u64, u32)],
    ) -> Option<Self> {
        None
    }
}

/// A heuristic or future learned value model sees only its viewer observation.
pub trait SearchEvaluator<O> {
    fn evaluate(&self, observation: &O, perspective: PlayerId) -> SearchScore;

    /// Names this evaluator's values, for a search to file them by: two
    /// evaluators with one tag value every position the same. `None`, the
    /// default, files nothing.
    fn memo_tag(&self) -> Option<Hash256> {
        None
    }

    /// Optional runtime identity for position adapters that can score a
    /// position directly with bit-for-bit identical results without
    /// materializing a full observation `O`.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
}

/// A moment a search must stop by, read from a clock the host supplies in
/// milliseconds, so that a search on a machine with no monotonic clock of
/// its own, a browser worker for one, still ends on time. A search past
/// its deadline is interrupted the way one past its node budget is.
#[derive(Debug, Clone, Copy)]
pub struct Deadline {
    /// The host's clock, in milliseconds on any fixed origin.
    pub now_ms: fn() -> u64,
    /// The reading of that clock the search must stop by.
    pub end_ms: u64,
}

impl Deadline {
    /// A deadline `budget_ms` from now on the process's own clock.
    #[must_use]
    pub fn after_ms(budget_ms: u64) -> Self {
        Self {
            now_ms: native_now_ms,
            end_ms: native_now_ms().saturating_add(budget_ms),
        }
    }

    #[must_use]
    pub fn passed(self) -> bool {
        (self.now_ms)() >= self.end_ms
    }
}

/// Milliseconds since this process first asked, on the native clock.
fn native_now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(std::time::Instant::now);
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[derive(Debug, Clone, Copy)]
pub struct SearchLimits {
    pub max_depth: u16,
    pub max_nodes: u64,
    pub max_rules_work: u64,
    pub work_per_transition: u32,
    pub actions_per_node: usize,
    pub table_entries: usize,
    /// When to stop whatever the budgets still allow.
    pub deadline: Option<Deadline>,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            max_depth: 6,
            max_nodes: 5_000,
            max_rules_work: 100_000,
            work_per_transition: 1_000,
            actions_per_node: 64,
            table_entries: 4_096,
            deadline: None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SearchStats {
    pub nodes: u64,
    pub transitions: u64,
    pub evaluations: u64,
    pub rules_work: u64,
    pub cache_hits: u64,
    pub cutoffs: u64,
    pub planning_steps: u64,
    pub cycle_exclusions: u64,
}

/// A completed depth is exact only for the sampled world and supplied evaluator
/// horizon/action set. It is never a solved hidden-information game value.
pub struct SearchReport<A> {
    pub action: Option<A>,
    pub score: Option<SearchScore>,
    pub completed_depth: u16,
    pub interrupted: bool,
    pub truncated_actions: bool,
    /// Every explored continuation closes a certified planning cycle.
    /// This is a bot-policy result, never a rules draw or terminal loss.
    pub no_progress: bool,
    /// What each of the root's candidates returned at
    /// [`Self::completed_depth`], in the order the search took them.
    ///
    /// This is what a leaf value is asked to order, and the search computes
    /// it at every decision and keeps only the winner. The chosen action's
    /// value is exact at that depth; another candidate's is an upper bound
    /// where it failed to raise alpha, so it is known to be no better than
    /// the chosen one, which is what a ranking target needs. Empty for a
    /// terminal root and for a search that completed no depth.
    pub root_values: Vec<(A, SearchScore)>,
    /// The best root candidate the first ply reached before the budget ran
    /// out, when no ply completed.
    ///
    /// `action` stays `None` then, because nothing completed and callers rely
    /// on that meaning. But a caller that must move anyway should prefer this
    /// to the first enumerated action. Enumeration order puts the empty attack
    /// and the empty block first, so a first-action fallback never attacks
    /// and never blocks, and the search runs out of budget precisely on the
    /// wide combat boards where that matters: 41% of the learning harness's
    /// searched decisions on the Shandalar roster fell back that way. The
    /// production policy already continues with a partial first ply; this
    /// gives the plain search the same option.
    pub partial_action: Option<A>,
    pub stats: SearchStats,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SearchError<E> {
    InvalidLimits,
    Position(E),
    NoLegalActions,
    ActionLimitViolation,
    ActionCoverageViolation,
    WorkLimitViolation,
    HorizonCostViolation,
    InvalidWorldCount,
    InformationMismatch,
    ActionSetMismatch,
}

impl<E: std::fmt::Debug> std::fmt::Display for SearchError<E> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "search: {self:?}")
    }
}

impl<E: std::fmt::Debug> std::error::Error for SearchError<E> {}

#[cfg(test)]
mod planning_tests;
#[cfg(test)]
mod proof_tests;
#[cfg(test)]
mod tests;
