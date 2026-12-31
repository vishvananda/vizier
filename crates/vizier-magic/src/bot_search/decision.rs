//! A search position whose edges are complete decisions: an announcement
//! with its prompts answered and its payment planned, or a single action the
//! rules ask for. Every edge that moves the game on costs one unit of
//! horizon; a pass that only hands priority over and a mana ability
//! activated on its own cost none. Nothing cancels, so there are no
//! planning cycles to exclude.
//!
//! A position is built only when something needs it. Most of a search
//! repeats work its game has already done, and what a search asks of a
//! position it has seen -- its key, whose move it is, whether the game is
//! over, whether a horizon may stop there, the actions it offers, the key
//! each of those reaches -- is filed in the game's memo. A child reached
//! by a decision the memo has seen taken from the same key starts
//! unbuilt, answers from the memo, and is built by taking that decision
//! from its parent only when a question has no filed answer: a leaf's
//! value, a decision the memo has not seen.

use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use vizier_core::{Hash256, PlayerId};

use crate::{
    HypotheticalPosition, MAX_SIMULATION_ACTIONS, SimulationDecision, SimulationDecisions,
    SimulationError, SimulationEvaluationObservation, SimulationHorizonCompletion,
    SimulationTransition,
};

use super::search_memo::{Facts, Offered, Origin, Reached, SearchMemo, VERIFY};
use super::{SearchActions, SearchPosition, SearchScore, SearchTransition};

/// Rules work one step of a decision may take while its edges are
/// enumerated; the search's own budget bounds the edge it then takes.
const STEP_WORK: u32 = 4_096;

/// The edges enumerated so far: how many were asked for, and the
/// decisions or the error the enumeration gave.
type EdgeCache = Mutex<Option<(usize, Result<Arc<SimulationDecisions>, SimulationError>)>>;

/// A position a decision reached, with the loop step the decision was.
type Arrived = (HypotheticalPosition, Option<(u64, u32)>);

/// A position of the search, shared by its clones. A search runs on one
/// thread, and a position's engine is not shared between threads, so the
/// sharing is counted without atomics.
#[derive(Clone)]
pub struct DecisionPosition {
    node: Rc<Node>,
}

struct Node {
    /// The position, once built.
    position: OnceLock<HypotheticalPosition>,
    /// How to build it when it was not built at once: the position it was
    /// reached from, the decision, and the rules work that decision was
    /// taken under.
    source: Option<(DecisionPosition, SimulationDecision, u32)>,
    /// The decisions enumerated so far, with the bound they were enumerated
    /// under: a search asks for its own bound, and a wide board offers far
    /// more declarations than any search reads.
    edges: EdgeCache,
    /// The decisions that announce nothing, enumerated alone for a search
    /// past its horizon when it had not enumerated them all.
    quiet_edges: EdgeCache,
    /// The loop step the decision that reached this position was.
    arrival: Option<(u64, u32)>,
    step_horizon: bool,
    /// Whether an announcing edge is ordered by the board once its stack
    /// has resolved, or by the board as it stands.
    settled_order: bool,
    memo: SearchMemo,
    /// Whether the memo outlives this search, so a leaf's value is worth a
    /// key to file it under: a later search is what reads it back.
    memo_shared: bool,
    /// This position's transposition key, computed once: the search's table
    /// asks for it and the memo files this position's facts under it. Read
    /// from the memo when the decision that reached it has reached it before.
    key: OnceLock<Hash256>,
    /// Fast single-search transposition key used when the memo is not shared
    /// across searches and the canonical `key` has not yet been requested.
    fast_key: OnceLock<Hash256>,
    /// Where this position was reached from, by what decision, with the
    /// work and horizon that took: under them the memo files where the
    /// decision leads once this position's key is computed.
    origin: Option<(Origin, SimulationDecision, Reached)>,
    /// Which enumerated edges the search took, for the profile's count of
    /// children built and never visited.
    #[cfg(feature = "runtime-profiling")]
    taken: Mutex<std::collections::BTreeSet<usize>>,
}

/// Counts the children this position built by executing a decision and the
/// search never took: work a lazier enumeration would not have done.
#[cfg(feature = "runtime-profiling")]
impl Drop for Node {
    fn drop(&mut self) {
        let Ok(Some((_, Ok(edges)))) = self.edges.get_mut().map(Option::take) else {
            return;
        };
        let Ok(taken) = self.taken.get_mut() else {
            return;
        };
        for (index, edge) in edges.edges.iter().enumerate() {
            if edge.position.is_some() && !taken.contains(&index) {
                crate::state::search_profile::count("built edge never taken");
                crate::state::search_profile::count_n(
                    "steps of built edges never taken",
                    edge.decision.steps.len() as u64,
                );
            }
        }
    }
}

impl Node {
    fn new(position: OnceLock<HypotheticalPosition>, memo: SearchMemo) -> Self {
        Self {
            position,
            source: None,
            edges: Mutex::new(None),
            quiet_edges: Mutex::new(None),
            arrival: None,
            step_horizon: false,
            settled_order: true,
            memo,
            memo_shared: false,
            key: OnceLock::new(),
            fast_key: OnceLock::new(),
            origin: None,
            #[cfg(feature = "runtime-profiling")]
            taken: Mutex::default(),
        }
    }
}

impl DecisionPosition {
    #[must_use]
    pub fn new(position: HypotheticalPosition) -> Self {
        Self {
            node: Rc::new(Node::new(
                OnceLock::from(if target_pruning() {
                    position.with_target_pruning()
                } else {
                    position
                }),
                SearchMemo::default(),
            )),
        }
    }

    /// This root's node, to set up before any search shares it.
    fn root(&mut self) -> &mut Node {
        Rc::get_mut(&mut self.node).expect("a root is set up before a search shares it")
    }

    /// Shares `memo` with this search, so what one search works out about
    /// its positions is read back by the next. Pass the same memo to every
    /// root of one game; a key names a whole position, so a memo is never
    /// wrong for a position it has not seen, only empty.
    #[must_use]
    pub fn sharing_memo(mut self, memo: SearchMemo) -> Self {
        let root = self.root();
        root.memo = memo;
        root.memo_shared = true;
        self
    }

    /// Compare ordinary play at future rule steps. Announcing an idle spell
    /// must not spend the lookahead and hide the opponent's upcoming attack.
    /// Node, rules-work and deadline budgets still bound every action.
    #[must_use]
    pub fn with_step_horizon(mut self) -> Self {
        self.root().step_horizon = true;
        self
    }

    /// Order a position's announcing edges by the board as each leaves it
    /// rather than once its stack has resolved. Settling resolves every
    /// object on the stack for every announcing edge of every position,
    /// which on a board of repeatable abilities costs more than searching the
    /// edges it orders.
    #[must_use]
    pub fn with_quick_order(mut self) -> Self {
        self.root().settled_order = false;
        self
    }

    /// Count the horizon in decisions again, as a root without
    /// [`Self::with_step_horizon`] does. Every decision that moves the game
    /// costs one unit, so a first ply is every decision once rather than
    /// every sequence of decisions to the next step.
    #[must_use]
    pub fn with_decision_horizon(mut self) -> Self {
        self.root().step_horizon = false;
        self
    }

    /// The position, built from its parent now if it was not built yet.
    ///
    /// # Panics
    /// When taking the decision again does not reach a position: the memo
    /// only offers a decision that reached one within the budget it holds.
    #[must_use]
    pub fn position(&self) -> &HypotheticalPosition {
        self.node.position.get_or_init(|| {
            let (parent, decision, budget) = self
                .node
                .source
                .as_ref()
                .expect("an unbuilt position has a source");
            crate::state::search_profile::count("position built later");
            match parent.reach(decision, *budget) {
                Ok(SearchTransition::Complete {
                    position: (position, _),
                    ..
                }) => position,
                _ => panic!("a decision the memo offered no longer reaches a position"),
            }
        })
    }

    /// Whether this position has enumerated its decisions.
    fn enumerated(&self) -> bool {
        self.node.edges.lock().expect("edge cache").is_some()
    }

    fn built(&self) -> Option<&HypotheticalPosition> {
        self.node.position.get()
    }

    fn memo(&self) -> std::sync::MutexGuard<'_, super::search_memo::MemoTables> {
        self.node.memo.lock().expect("memo")
    }

    /// What the memo holds about this position, when its key is known and
    /// the memo has seen it.
    fn facts(&self) -> Option<Facts> {
        let key = self.node.key.get()?;
        self.memo().facts(*key).cloned()
    }

    /// A fact read from the memo when this position was not built, or
    /// computed from the position otherwise. Under verification a fact
    /// read back is computed as well and required equal.
    fn fact<T: PartialEq + std::fmt::Debug>(
        &self,
        read: impl FnOnce(&Facts) -> Option<T>,
        compute: impl FnOnce(&HypotheticalPosition) -> T,
    ) -> T {
        if self.built().is_none()
            && let Some(known) = self.facts().as_ref().and_then(read)
        {
            crate::state::search_profile::count("fact read back");
            if VERIFY {
                assert_eq!(
                    known,
                    compute(self.position()),
                    "a fact read back differs from the position's"
                );
            }
            return known;
        }
        compute(self.position())
    }

    /// Files whose move it is, whether the game is over and whether a
    /// horizon may stop here, once this position's key is known.
    fn file_facts(&self, key: Hash256, position: &HypotheticalPosition) {
        let facts = Facts {
            actor: position.actor(),
            winners: position.terminal().map(|terminal| terminal.winners),
            horizon: horizon_completion(position),
            actions: std::collections::BTreeMap::new(),
        };
        self.memo().file(key, facts);
    }

    /// The actor's progress once what it announced resolves: the board once
    /// the whole stack has resolved. Read back from the memo when this
    /// search has settled the position before.
    fn resolved_progress(
        &self,
        decision: &SimulationDecision,
        position: &HypotheticalPosition,
        actor: PlayerId,
    ) -> Option<i64> {
        let key = SearchPosition::transposition_key(self);
        let known = self.memo().settled(key, decision).copied();
        if let Some(found) = known
            && !VERIFY
        {
            crate::state::search_profile::count("settle memo hit");
            return found;
        }
        let activity = crate::state::search_profile::activity("settle");
        crate::state::search_profile::count("settle");
        let found = settled(position, actor).map(|position| position.progress(actor));
        drop(activity);
        if let Some(known) = known {
            assert_eq!(known, found, "a settled announcement read back differs");
        }
        self.memo().settle(key, decision, found);
        found
    }

    /// A position this one's search reaches by `decision`, built, sharing
    /// its memo, with its key read back if the decision has reached it
    /// before.
    fn child(
        &self,
        position: HypotheticalPosition,
        decision: Option<&SimulationDecision>,
        reached: Reached,
    ) -> Self {
        let origin = self
            .node
            .key
            .get()
            .zip(decision)
            .filter(|_| position.key_is_route_free())
            .map(|(key, decision)| ((*key, self.node.step_horizon), decision.clone(), reached));
        let key = OnceLock::new();
        let known = origin
            .as_ref()
            .and_then(|(from, decision, _)| self.memo().reached(*from, decision));
        if let Some(known) = known {
            crate::state::search_profile::count("key read back");
            if VERIFY {
                assert_eq!(
                    known,
                    Reached {
                        key: position.transposition_key(),
                        ..reached
                    },
                    "a key read back differs from the position's"
                );
            }
            let _ = key.set(known.key);
        }
        let position = if !self.node.memo_shared {
            position.with_direct_handles()
        } else {
            position
        };
        let mut node = Node::new(OnceLock::from(position), Arc::clone(&self.node.memo));
        node.arrival = reached.arrival;
        node.step_horizon = self.node.step_horizon;
        node.settled_order = self.node.settled_order;
        node.memo_shared = self.node.memo_shared;
        node.key = key;
        node.origin = origin;
        Self {
            node: Rc::new(node),
        }
    }

    /// A position this one's search reaches by `decision`, left unbuilt:
    /// the memo knows where the decision leads.
    fn unbuilt_child(&self, decision: &SimulationDecision, reached: Reached, budget: u32) -> Self {
        crate::state::search_profile::count("position left unbuilt");
        let mut node = Node::new(OnceLock::new(), Arc::clone(&self.node.memo));
        node.source = Some((self.clone(), decision.clone(), budget));
        node.arrival = reached.arrival;
        node.step_horizon = self.node.step_horizon;
        node.settled_order = self.node.settled_order;
        node.memo_shared = self.node.memo_shared;
        node.key = OnceLock::from(reached.key);
        Self {
            node: Rc::new(node),
        }
    }

    /// The decisions from this position, enumerated once and shared by the
    /// actions and the edges the search then takes. They come in the order
    /// the actor would try them: the edge that reaches the most progress
    /// for the actor first, ties in enumeration order. An announcement is
    /// read by what it does once it resolves, when passing would resolve
    /// it, since until then the board shows nothing of it. A search takes
    /// them all; the order only decides which line it reads first.
    ///
    /// Enumeration stops one past `limit`, which tells a bounded prefix from
    /// an exhaustive one as well as the full domain would: a wide board
    /// offers thousands of declarations, and a search reads its own bound
    /// of them. A later call with a larger bound enumerates again only if
    /// the first stopped short.
    fn edges(&self, limit: usize) -> Result<Arc<SimulationDecisions>, SimulationError> {
        self.edges_with_hit(limit).map(|(edges, _)| edges)
    }

    fn edges_with_hit(
        &self,
        limit: usize,
    ) -> Result<(Arc<SimulationDecisions>, bool), SimulationError> {
        let bound = limit.saturating_add(1).min(MAX_SIMULATION_ACTIONS);
        let mut cached = self.node.edges.lock().expect("edge cache");
        if let Some((enumerated, result)) = cached.as_ref()
            && (*enumerated >= bound || result.as_ref().is_ok_and(|decisions| decisions.exhaustive))
        {
            return result.clone().map(|edges| (edges, true));
        }
        // When a pure-deferred combat declaration node is enumerated under
        // single-search MCTS, enumerate a modest batch upfront (and grow
        // geometrically on any further widening) so widening hits the cache
        // without re-scanning the battlefield.
        let fetch_bound = if self.position().is_combat_declaration_window() {
            if cached.as_ref().is_some_and(|(_, prev)| {
                prev.as_ref()
                    .is_ok_and(|d| d.edges.iter().all(|e| e.position.is_none()))
            }) {
                bound.saturating_mul(2).max(24).min(MAX_SIMULATION_ACTIONS)
            } else if cached.is_none()
                && self.node.key.get().is_none()
                && !self.node.memo_shared
                && self.position().uses_direct_handles()
            {
                bound.max(16).min(MAX_SIMULATION_ACTIONS)
            } else {
                bound
            }
        } else {
            bound
        };
        let result = self.enumerate(fetch_bound);
        *cached = Some((fetch_bound, result.clone()));
        result.map(|edges| (edges, false))
    }

    /// The decisions that announce nothing, under `limit` as
    /// [`Self::edges`] bounds them.
    fn quiet_edges(&self, limit: usize) -> Result<Arc<SimulationDecisions>, SimulationError> {
        let bound = limit.saturating_add(1).min(MAX_SIMULATION_ACTIONS);
        let mut cached = self.node.quiet_edges.lock().expect("edge cache");
        if let Some((enumerated, result)) = cached.as_ref()
            && (*enumerated >= bound || result.as_ref().is_ok_and(|decisions| decisions.exhaustive))
        {
            return result.clone();
        }
        let result = {
            let _activity = crate::state::search_profile::activity("enumerate");
            crate::state::search_profile::count("quiet enumeration");
            self.position()
                .quiet_decisions_direct(bound, STEP_WORK)
                .map(Arc::new)
        };
        *cached = Some((bound, result.clone()));
        result
    }

    fn enumerate(&self, bound: usize) -> Result<Arc<SimulationDecisions>, SimulationError> {
        let position = self.position();
        let activity = crate::state::search_profile::activity("enumerate");
        crate::state::search_profile::count("enumeration");
        if crate::state::search_profile::counting() {
            crate::state::search_profile::repeated(
                "enumeration",
                (
                    "enumeration repeated in search",
                    "enumeration repeated in game",
                ),
                SearchPosition::transposition_key(self),
            );
        }
        let actor = position.actor();
        if !position.uses_direct_handles()
            && float_mana_pruned()
            && !(self.node.settled_order && settle_order())
            && bound >= 1
            && position.priority_window_open()
            && !position.has_cached_context()
            && position.engine().priority_only_pass_ignoring_mana(actor)
        {
            let pass_edge = crate::SimulationDecisionEdge {
                decision: SimulationDecision {
                    steps: vec![crate::SimulationAction {
                        player: actor,
                        kind: crate::SimulationActionKind::Pass,
                    }],
                },
                position: None,
                work_used: 0,
            };
            if crate::state::verifying_memos() {
                let mut ref_decisions =
                    position.decisions_for_search(MAX_SIMULATION_ACTIONS, STEP_WORK)?;
                if ref_decisions
                    .edges
                    .iter()
                    .any(|edge| !floats_mana(&edge.decision))
                {
                    ref_decisions
                        .edges
                        .retain(|edge| !floats_mana(&edge.decision));
                }
                assert_eq!(
                    ref_decisions.edges.len(),
                    1,
                    "priority_only_pass_ignoring_mana disagreed on edge count: {:?}",
                    ref_decisions
                        .edges
                        .iter()
                        .map(|e| &e.decision)
                        .collect::<Vec<_>>()
                );
                assert_eq!(
                    ref_decisions.edges[0].decision, pass_edge.decision,
                    "priority_only_pass_ignoring_mana disagreed on decision"
                );
            }
            drop(activity);
            crate::state::search_profile::count_n("edge", 1);
            return Ok(Arc::new(SimulationDecisions {
                edges: vec![pass_edge],
                complete: true,
                exhaustive: true,
            }));
        }
        let decisions = if self.node.settled_order && settle_order() {
            position.decisions(bound, STEP_WORK)
        } else {
            position.decisions_for_search_direct(bound, STEP_WORK, float_mana_pruned())
        };
        drop(activity);
        if let Ok(decisions) = &decisions {
            let built = decisions
                .edges
                .iter()
                .filter(|edge| edge.position.is_some());
            crate::state::search_profile::count_n("edge", decisions.edges.len() as u64);
            crate::state::search_profile::count_n("built edge", built.count() as u64);
        }
        decisions
            .map(|mut decisions| {
                // A mana ability activated on its own is the same source
                // activated later by the payment that spends the mana, or
                // mana that empties unspent. Offering it anyway, once for
                // each color a source can make, gave every priority a
                // handful of moves that cost no horizon and led nowhere.
                if float_mana_pruned()
                    && decisions
                        .edges
                        .iter()
                        .any(|edge| !floats_mana(&edge.decision))
                {
                    decisions.edges.retain(|edge| !floats_mana(&edge.decision));
                }
                if decisions.edges.len() <= 1 {
                    return decisions;
                }
                // An edge whose position waits for the search is read
                // as this position: a declaration or a pass shows
                // nothing of itself until the rules act on it.
                let _span = crate::state::profile::span("edge_order");
                let _activity = crate::state::search_profile::activity("order");
                if decisions.edges.iter().all(|edge| edge.position.is_none()) {
                    // All edges are deferred: `here.0` and `here.1` are
                    // constant offsets across every edge, so sorting by
                    // relative deltas produces the identical order without
                    // deriving `position.progress(actor)`.
                    decisions.edges.sort_by_cached_key(|edge| {
                        let (delta_progress, delta_stack) =
                            deferred_quick_order_delta(&edge.decision);
                        (std::cmp::Reverse(delta_progress), delta_stack)
                    });
                    return decisions;
                }
                let here = (position.progress(actor), position.stack_size());
                // Ties go to the edge that leaves less on the stack:
                // resolving what is pending before adding to it.
                decisions.edges.sort_by_cached_key(|edge| {
                    let Some(reached) = edge.position.as_deref() else {
                        let (delta_progress, delta_stack) =
                            deferred_quick_order_delta(&edge.decision);
                        return (
                            std::cmp::Reverse(here.0 + delta_progress),
                            here.1 + delta_stack,
                        );
                    };
                    let progress = reached.progress(actor);
                    let resolved =
                        (self.node.settled_order && settle_order() && edge.decision.announces())
                            .then(|| self.resolved_progress(&edge.decision, reached, actor))
                            .flatten();
                    (
                        std::cmp::Reverse(resolved.map_or(progress, |value| value.max(progress))),
                        reached.stack_size(),
                    )
                });
                decisions
            })
            .map(Arc::new)
    }

    /// The actions offered under `limit`, all of them or only the quiescent
    /// ones, read from the memo when this position was not built.
    fn actions(
        &self,
        limit: usize,
        quiescent: bool,
    ) -> Result<SearchActions<SimulationDecision>, SimulationError> {
        let bound = (limit, quiescent);
        if self.built().is_none()
            && let Some(offered) = self
                .facts()
                .and_then(|facts| facts.actions.get(&bound).cloned())
        {
            crate::state::search_profile::count("actions read back");
            if VERIFY {
                assert_eq!(
                    *offered,
                    self.offered(limit, quiescent)?,
                    "actions read back differ from the position's"
                );
            }
            return Ok(SearchActions {
                actions: offered.actions.clone(),
                complete: offered.complete,
                enumeration_complete: offered.enumeration_complete,
            });
        }
        let offered = self.offered(limit, quiescent)?;
        if let Some(key) = self.node.key.get() {
            let actions = SearchActions {
                actions: offered.actions.clone(),
                complete: offered.complete,
                enumeration_complete: offered.enumeration_complete,
            };
            self.memo().offer(*key, bound, Arc::new(offered));
            Ok(actions)
        } else {
            Ok(SearchActions {
                actions: offered.actions,
                complete: offered.complete,
                enumeration_complete: offered.enumeration_complete,
            })
        }
    }

    /// The enumerated decisions a search takes, as the memo files them.
    /// Under an assumption of unbounded mana, the loop's own announcements
    /// are not among them: the assumption is what they were for.
    fn offered(&self, limit: usize, quiescent: bool) -> Result<Offered, SimulationError> {
        let edges = if quiescent && quiet_enumeration() && !self.enumerated() {
            self.quiet_edges(limit)?
        } else {
            self.edges(limit)?
        };
        let position = self.position();
        let within = edges.edges.len() <= limit;
        let excluded = position.assumed_loop_steps(position.actor());
        let mut actions = Vec::with_capacity(edges.edges.len().min(limit));
        for edge in edges.edges.iter().take(limit) {
            let decision = &edge.decision;
            if quiescent && decision.announces() {
                continue;
            }
            if !excluded.is_empty()
                && position
                    .loop_step_of(decision)
                    .is_some_and(|step| excluded.contains(&step))
            {
                continue;
            }
            actions.push(decision.clone());
        }
        Ok(Offered {
            actions,
            complete: edges.complete && edges.exhaustive && within,
            enumeration_complete: edges.exhaustive && within,
        })
    }

    /// Takes `action` from this position: the position it reaches, with the
    /// loop step it was, after the forced continuation that follows.
    fn reach(
        &self,
        action: &SimulationDecision,
        work_budget: u32,
    ) -> Result<SearchTransition<Arrived>, SimulationError> {
        let here = self.position();
        // A declaration or a pass was enumerated without a position, so it
        // is forked here rather than looked up among hundreds of edges. An
        // announcement's position is read from the edges when this position
        // enumerated them, and taken again when its actions were read back.
        let enumerated = if action.waits_for_the_search() {
            None
        } else {
            let cached = self.node.edges.lock().expect("edge cache");
            cached.as_ref().and_then(|(_, result)| {
                let edges = result.as_ref().ok()?;
                let (index, edge) = edges
                    .edges
                    .iter()
                    .enumerate()
                    .find(|(_, edge)| edge.decision == *action)?;
                #[cfg(feature = "runtime-profiling")]
                self.node.taken.lock().expect("taken edges").insert(index);
                #[cfg(not(feature = "runtime-profiling"))]
                let _ = index;
                Some((edge.position.as_deref()?.clone(), edge.work_used))
            })
        };
        if enumerated.is_some() {
            crate::state::search_profile::count("expand from built edge");
        }
        let Some((position, used)) = (match enumerated {
            Some(found) => Some(found),
            None => here.advance_decision(action, work_budget)?,
        }) else {
            return Ok(SearchTransition::WorkLimit { work_used: 0 });
        };
        let used = used.min(work_budget);
        let arrival = here.loop_step_of(action);
        // A decision that moves the game on costs one unit of horizon. A
        // pass that only hands priority over and a mana ability activated
        // on its own do not: the step, the stack and whose move it is are
        // as they were, so what follows is read at this depth. Otherwise a
        // horizon that counts decisions rewards whatever pushes the
        // opponent's next real decision past it, and mana is tapped for
        // nothing.
        let cost = u16::from(!match action.steps.first().map(|step| &step.kind) {
            Some(crate::SimulationActionKind::Pass) => {
                action.steps.len() == 1 && here.handed_priority_over(&position)
            }
            Some(crate::SimulationActionKind::ActivateMana { .. }) => {
                here.kept_priority_in(&position)
            }
            _ => false,
        });
        // The rules may now force a sequence of singleton continuations, such
        // as an opponent with nothing to do but pass; follow them as one edge.
        let step = here.step_ordinal().filter(|_| self.node.step_horizon);
        Ok(
            match super::engine::advance_forced_until_step(position, used, cost, work_budget, step)?
            {
                SearchTransition::Complete {
                    position,
                    work_used,
                    horizon_cost,
                } => SearchTransition::Complete {
                    horizon_cost: if self.node.step_horizon && here.step_ordinal().is_some() {
                        u16::from(here.step_ordinal() != position.step_ordinal())
                    } else {
                        horizon_cost
                    },
                    position: (position, arrival),
                    work_used,
                },
                SearchTransition::WorkLimit { work_used } => {
                    SearchTransition::WorkLimit { work_used }
                }
                SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
            },
        )
    }
}

/// Whether a horizon has to wait at `position` for the exchange in progress.
/// Whether every expansion is printed, under `VIZIER_EDGE_TRACE`: what a
/// search that completes no ply is spending its nodes on.
fn edge_trace() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("VIZIER_EDGE_TRACE").is_some())
}

/// Whether an announcing edge is ordered by the board once its stack has
/// resolved, as it is unless `VIZIER_NO_SETTLE_ORDER` measures without.
fn settle_order() -> bool {
    static SETTLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SETTLE.get_or_init(|| std::env::var_os("VIZIER_NO_SETTLE_ORDER").is_none())
}

/// Whether a search past its horizon enumerates only the decisions that
/// announce nothing, as it does unless `VIZIER_FULL_QUIET` measures without.
fn quiet_enumeration() -> bool {
    static QUIET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *QUIET.get_or_init(|| std::env::var_os("VIZIER_FULL_QUIET").is_none())
}

/// Whether a mana ability activated on its own is left out of a search, as
/// it is unless `VIZIER_FLOAT_MANA` measures with it.
fn float_mana_pruned() -> bool {
    static PRUNED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PRUNED.get_or_init(|| std::env::var_os("VIZIER_FLOAT_MANA").is_none())
}

fn floats_mana(decision: &SimulationDecision) -> bool {
    matches!(
        decision.steps.first().map(|step| &step.kind),
        Some(crate::SimulationActionKind::ActivateMana { .. })
    )
}

/// Quick-order `(progress_delta, stack_delta)` estimate for an edge whose
/// position was deferred analytically until search expands it, matching
/// [`HypotheticalPosition::progress`] on basic land drops, simple spells, and
/// simple activations without executing `submit_once`.
fn deferred_quick_order_delta(decision: &SimulationDecision) -> (i64, usize) {
    match decision.steps.first().map(|step| &step.kind) {
        // Basic land from hand: -1 hand card (+20) and +1 untapped land (+10).
        Some(crate::SimulationActionKind::PlayLand(_)) => (30, 0),
        // Simple spell from hand: -1 hand card (+20), -10 per tapped source,
        // +1 spell on stack.
        Some(crate::SimulationActionKind::Cast(_)) => {
            let tapped = decision
                .steps
                .last()
                .map_or(0_i64, |step| match &step.kind {
                    crate::SimulationActionKind::Pay(sel) => {
                        i64::try_from(sel.sources.len()).unwrap_or(0)
                    }
                    _ => 0,
                });
            (20 - tapped * 10, 1)
        }
        // Simple activated ability: -10 per tapped mana source, +1 ability on stack.
        Some(crate::SimulationActionKind::ActivateAbility { .. }) => {
            let tapped = decision
                .steps
                .last()
                .map_or(0_i64, |step| match &step.kind {
                    crate::SimulationActionKind::Pay(sel) => {
                        i64::try_from(sel.sources.len()).unwrap_or(0)
                    }
                    _ => 0,
                });
            (-tapped * 10, 1)
        }
        _ => (0, 0),
    }
}

fn horizon_completion(position: &HypotheticalPosition) -> bool {
    match position.horizon_completion() {
        Some(
            SimulationHorizonCompletion::StackResolution
            | SimulationHorizonCompletion::CombatDamage,
        ) => true,
        Some(SimulationHorizonCompletion::ScheduledEvent) => scheduled_completion(),
        _ => false,
    }
}

thread_local! {
    static SCHEDULED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Sets whether this thread's searches play a scheduled event out before
/// scoring: `Some` as said, `None` the default. A harness comparing the
/// two sets it for each seat's search.
pub fn set_scheduled_completion(played: Option<bool>) {
    SCHEDULED.set(played);
}

/// Whether a position with an event scheduled this turn is played out to
/// it before it is scored: as this thread was told, or unless
/// `VIZIER_NO_SCHEDULED_COMPLETION` measures without.
fn scheduled_completion() -> bool {
    static PLAYED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    SCHEDULED.get().unwrap_or_else(|| {
        *PLAYED.get_or_init(|| std::env::var_os("VIZIER_NO_SCHEDULED_COMPLETION").is_none())
    })
}

thread_local! {
    static PRUNING: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Sets whether this thread's search roots leave out the targets an ability
/// plainly wastes itself on: `Some` as said, `None` the default. A harness
/// comparing the two sets it for each seat's search.
pub fn set_target_pruning(pruned: Option<bool>) {
    PRUNING.set(pruned);
}

/// Whether a search root prunes targets: as this thread was told, or unless
/// `VIZIER_NO_TARGET_PRUNING` measures without.
fn target_pruning() -> bool {
    static PRUNED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    PRUNING.get().unwrap_or_else(|| {
        *PRUNED.get_or_init(|| std::env::var_os("VIZIER_NO_TARGET_PRUNING").is_none())
    })
}

/// The position once everything pending has resolved: `actor` passes
/// priority, the rules run every forced continuation, and it passes again
/// while anything remains on the stack and it still holds priority. `None`
/// when someone else gets to decide first, or the work runs out.
fn settled(position: &HypotheticalPosition, actor: PlayerId) -> Option<HypotheticalPosition> {
    let mut current = position.clone();
    for _ in 0..8 {
        if current.terminal().is_some() || current.stack_size() == 0 {
            break;
        }
        if current.actor() != actor {
            return None;
        }
        let SimulationTransition::Complete {
            position: passed, ..
        } = current.advance_pass(STEP_WORK).ok()?
        else {
            return None;
        };
        current = match super::engine::advance_forced(passed, 0, 1, STEP_WORK).ok()? {
            SearchTransition::Complete { position, .. } => position,
            SearchTransition::WorkLimit { .. } | SearchTransition::Illegal { .. } => {
                return None;
            }
        };
    }
    Some(current)
}

impl SearchPosition for DecisionPosition {
    type Action = SimulationDecision;
    type Observation = SimulationEvaluationObservation;
    type Error = SimulationError;

    fn actor(&self) -> PlayerId {
        self.fact(|facts| Some(facts.actor), HypotheticalPosition::actor)
    }
    fn census_label(&self, action: &Self::Action) -> Option<String> {
        Some(census_label(self.position(), action))
    }
    fn pass_through(
        &self,
        work_budget: u32,
    ) -> Result<Option<SearchTransition<Self>>, Self::Error> {
        let position = self.position();
        if !position.priority_window_open() || !horizon_completion(position) {
            return Ok(None);
        }
        let _activity = crate::state::search_profile::activity("expand");
        Ok(Some(
            match super::engine::pass_through(position.clone(), work_budget, |position| {
                !horizon_completion(position)
            })? {
                SearchTransition::Complete {
                    position,
                    work_used,
                    ..
                } => SearchTransition::Complete {
                    position: self.child(
                        position,
                        None,
                        Reached {
                            key: Hash256::ZERO,
                            work_used,
                            horizon_cost: 0,
                            arrival: None,
                        },
                    ),
                    work_used,
                    horizon_cost: 0,
                },
                SearchTransition::WorkLimit { work_used } => {
                    SearchTransition::WorkLimit { work_used }
                }
                SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
            },
        ))
    }
    fn action_commitment(&self, action: &Self::Action) -> u8 {
        u8::from(!matches!(
            action.steps.as_slice(),
            [crate::SimulationAction {
                kind: crate::SimulationActionKind::Pass,
                ..
            }]
        ))
    }
    fn terminal_score(&self, perspective: PlayerId) -> Option<SearchScore> {
        let winners = self.fact(
            |facts| Some(facts.winners.clone()),
            |position| position.terminal().map(|terminal| terminal.winners),
        )?;
        Some(if winners.is_empty() {
            SearchScore::DRAW
        } else if winners.contains(&perspective) {
            SearchScore::WIN
        } else {
            SearchScore::LOSS
        })
    }
    fn observe(&self, viewer: PlayerId) -> Self::Observation {
        self.position().observe_for_evaluation(viewer)
    }
    /// Filed under the position's key, computed here if it was not and the
    /// memo outlives this search, so the next search that reaches this leaf
    /// reads its value back without building it, and without building the
    /// positions above it. A search with a memo of its own files a value
    /// only under a key it already has: a key costs more than the value.
    fn evaluate<E: super::SearchEvaluator<Self::Observation> + ?Sized>(
        &self,
        evaluator: &E,
        perspective: PlayerId,
    ) -> SearchScore {
        let Some(tag) = (self.node.memo_shared || self.node.key.get().is_some())
            .then(|| evaluator.memo_tag())
            .flatten()
        else {
            return super::evaluation::evaluate_hypothetical(
                self.position(),
                evaluator,
                perspective,
            );
        };
        let filed = (SearchPosition::transposition_key(self), perspective, tag);
        let known = self.memo().value(filed);
        if let Some(value) = known
            && !VERIFY
        {
            crate::state::search_profile::count("value read back");
            return value;
        }
        let value =
            super::evaluation::evaluate_hypothetical(self.position(), evaluator, perspective);
        if let Some(known) = known {
            assert_eq!(
                known, value,
                "a value read back differs from the position's"
            );
        }
        self.memo().value_of(filed, value);
        value
    }
    fn transposition_key(&self) -> Hash256 {
        *self.node.key.get_or_init(|| {
            let position = self.position();
            let key = position.transposition_key();
            if let Some((from, decision, reached)) = &self.node.origin {
                self.memo()
                    .reach(*from, decision, Reached { key, ..*reached });
            }
            self.file_facts(key, position);
            key
        })
    }
    fn fast_transposition_key(&self) -> Hash256 {
        if self.node.memo_shared || self.node.key.get().is_some() {
            return SearchPosition::transposition_key(self);
        }
        *self
            .node
            .fast_key
            .get_or_init(|| self.position().fast_transposition_key())
    }
    fn proof_key(&self) -> Hash256 {
        self.position().proof_key()
    }
    fn information_key(&self, viewer: PlayerId) -> Hash256 {
        self.position().information_key(viewer)
    }
    fn requires_horizon_completion(&self) -> bool {
        self.fact(|facts| Some(facts.horizon), horizon_completion)
    }
    /// The witness is read from the board once everything pending has
    /// resolved: two positions that settle to one board with more mana show
    /// a loop whether it left something on the stack or not, so a chain of
    /// activations that pays for itself is a loop too.
    fn resource_loop_witness(&self, player: PlayerId) -> Option<(Hash256, Vec<u32>)> {
        settled(self.position(), player)?
            .mana_loop_witness(player)
            .map(|(key, pool)| (key, pool.to_vec()))
    }
    fn arrival(&self) -> Option<(u64, u32)> {
        self.node.arrival
    }
    fn loop_step_of(&self, action: &Self::Action) -> Option<(u64, u32)> {
        self.position().loop_step_of(action)
    }
    fn assume_unbounded_resources(
        &self,
        player: PlayerId,
        kinds: &[usize],
        loop_steps: &[(u64, u32)],
    ) -> Option<Self> {
        let kinds: Option<Vec<_>> = kinds
            .iter()
            .map(|index| crate::MANA_KINDS.get(*index).copied())
            .collect();
        let kinds = kinds?;
        self.position()
            .assume_unbounded_mana(player, &kinds, loop_steps)
            .map(|position| {
                self.child(
                    position,
                    None,
                    Reached {
                        key: Hash256::ZERO,
                        work_used: 0,
                        horizon_cost: 0,
                        arrival: self.node.arrival,
                    },
                )
            })
    }

    fn legal_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.actions(limit, false)
    }

    fn legal_actions_after(
        &self,
        already: usize,
        limit: usize,
    ) -> Result<Option<(usize, SearchActions<Self::Action>)>, Self::Error> {
        if already == 0 || self.built().is_none() || self.node.key.get().is_some() {
            return Ok(None);
        }
        let position = self.position();
        if !position.assumed_loop_steps(position.actor()).is_empty() {
            return Ok(None);
        }
        let (edges, cache_hit) = self.edges_with_hit(limit)?;
        if !cache_hit
            && !(position.is_combat_declaration_window()
                && edges.edges.iter().all(|edge| edge.position.is_none()))
        {
            return Ok(None);
        }
        let total = edges.edges.len().min(limit);
        let within = edges.edges.len() <= limit;
        let skip = already.min(total);
        let mut actions = Vec::with_capacity(total - skip);
        for edge in &edges.edges[skip..total] {
            actions.push(edge.decision.clone());
        }
        Ok(Some((
            total,
            SearchActions {
                actions,
                complete: edges.complete && edges.exhaustive && within,
                enumeration_complete: edges.exhaustive && within,
            },
        )))
    }

    fn quiescent_actions(&self, limit: usize) -> Result<SearchActions<Self::Action>, Self::Error> {
        self.actions(limit, true)
    }

    fn fork_after(
        &self,
        action: &Self::Action,
        work_budget: u32,
    ) -> Result<SearchTransition<Self>, Self::Error> {
        let _activity = crate::state::search_profile::activity("expand");
        crate::state::search_profile::count("expand");
        if edge_trace() {
            let position = self.position();
            let view = position.engine().project(position.actor());
            eprintln!(
                "EDGE turn {} {:?}/{:?} actor {:?} stack {} -> {:?}",
                view.turn.ordinal,
                view.turn.phase,
                view.turn.step,
                position.actor(),
                view.stack.len(),
                action
                    .steps
                    .iter()
                    .map(|step| format!("{:?}", step.kind))
                    .collect::<Vec<_>>()
            );
        }
        if crate::state::search_profile::counting() {
            let mut edge = vizier_core::CanonicalHasher::new(b"vizier-search-profile-edge-v1");
            edge.hash(SearchPosition::transposition_key(self));
            edge.bytes(format!("{action:?}").as_bytes());
            crate::state::search_profile::repeated(
                "expand",
                ("expand repeated in search", "expand repeated in game"),
                edge.finish(),
            );
        }
        // Where the decision leads is read back when it has been taken from
        // this key before within a budget this one covers: the rules work a
        // transition takes does not depend on its budget, only whether it
        // fits. The child is then built only if something needs it.
        let known = self.node.key.get().and_then(|key| {
            self.memo()
                .reached((*key, self.node.step_horizon), action)
                .filter(|reached| reached.work_used < work_budget)
        });
        if let Some(reached) = known
            && !VERIFY
        {
            return Ok(SearchTransition::Complete {
                position: self.unbuilt_child(action, reached, work_budget),
                work_used: reached.work_used,
                horizon_cost: reached.horizon_cost,
            });
        }
        Ok(match self.reach(action, work_budget)? {
            SearchTransition::Complete {
                position: (position, arrival),
                work_used,
                horizon_cost,
            } => {
                let reached = Reached {
                    key: Hash256::ZERO,
                    work_used,
                    horizon_cost,
                    arrival,
                };
                let child = self.child(position, Some(action), reached);
                if let Some(known) = known {
                    // Under verification the child is built and compared,
                    // and handed back unbuilt all the same, so its facts
                    // are read back and checked too.
                    assert_eq!(
                        known,
                        Reached {
                            key: SearchPosition::transposition_key(&child),
                            ..reached
                        },
                        "where a decision leads read back differs"
                    );
                    return Ok(SearchTransition::Complete {
                        position: self.unbuilt_child(action, known, work_budget),
                        work_used,
                        horizon_cost,
                    });
                }
                SearchTransition::Complete {
                    position: child,
                    work_used,
                    horizon_cost,
                }
            }
            SearchTransition::WorkLimit { work_used } => SearchTransition::WorkLimit { work_used },
            SearchTransition::Illegal { work_used } => SearchTransition::Illegal { work_used },
        })
    }
}

/// A decision's kind, for the edge census: its steps by kind, what it
/// announces named, runs of payment steps as one, and how many creatures a
/// combat declaration names.
fn census_label(position: &HypotheticalPosition, decision: &SimulationDecision) -> String {
    use crate::SimulationActionKind as Kind;
    let mut parts: Vec<String> = Vec::new();
    for step in &decision.steps {
        let part = match &step.kind {
            Kind::Cast(handle) => {
                format!("Cast {}", position.card_name(*handle).unwrap_or_default())
            }
            Kind::ActivateAbility { source, ordinal } => format!(
                "Activate {}#{ordinal}",
                position.card_name(*source).unwrap_or_default()
            ),
            Kind::Attack { attackers, .. } => format!("Attack({})", attackers.len()),
            Kind::Block(pairs) => format!("Block({})", pairs.len()),
            kind => {
                let name = format!("{kind:?}");
                let name = name
                    .split(|character: char| !character.is_alphanumeric())
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                if name.starts_with("Pay") || name == "CommitPayment" || name == "SpendFloating" {
                    "Pay".to_owned()
                } else {
                    name
                }
            }
        };
        if parts.last() != Some(&part) {
            parts.push(part);
        }
    }
    parts.join(" > ")
}
