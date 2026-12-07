//! A proof search: depth-first over decision edges, OR at the perspective's
//! decisions and AND at everyone else's, with no horizon evaluation. A
//! position is proven when the perspective can force a terminal win from it
//! and refuted when it cannot; the table remembers both for good, and
//! remembers how deep a search found neither.
//!
//! Under a turn objective every line ends inside the turn, so the search is
//! finite but for loops that keep making new states, which the path bound
//! stops. A loop that comes back to a position already on the line is
//! refuted at once: whoever came back made no progress, and a win that
//! needed the loop is a win without it. Such a refutation holds on this
//! line only, so it is not remembered below the position it came back to.
//!
//! A loop that comes back to the same board with more resources is progress the
//! perspective can repeat: when its own decisions alone led from a position
//! to one whose only difference is a larger pool, the search goes on under
//! the assumption that any amount of the kinds that grew is available, and
//! the line it proves from there is played one decision at a time until the
//! real pool suffices. What a loop produces depends on nothing the pool
//! could forbid, so the assumption claims no more than the loop delivers.

use vizier_core::{Hash256, PlayerId};

use super::{
    Deadline, SearchActions, SearchError, SearchPosition, SearchScore, SearchStats,
    SearchTransition,
};

#[derive(Debug, Clone, Copy)]
pub struct ProofLimits {
    pub max_nodes: u64,
    /// Longest line searched, in decisions.
    pub max_depth: u16,
    pub work_per_transition: u32,
    pub actions_per_node: usize,
    pub table_entries: usize,
    /// When to stop whatever the budget still allows.
    pub deadline: Option<Deadline>,
}

impl Default for ProofLimits {
    fn default() -> Self {
        Self {
            max_nodes: 100_000,
            max_depth: 64,
            work_per_transition: 4_096,
            actions_per_node: 256,
            table_entries: 65_536,
            deadline: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofValue {
    /// The perspective forces a terminal win from here.
    Proven,
    /// Every line from here ends without a win for the perspective.
    Refuted,
    /// Neither was found within the depth or the budget.
    Unknown,
}

pub struct ProofReport<A> {
    pub value: ProofValue,
    /// A winning line when proven: the perspective's decisions and the
    /// replies met along it.
    pub line: Vec<A>,
    pub interrupted: bool,
    pub stats: SearchStats,
    /// For the first plies, the edges searched under the last position
    /// reached at that ply, with the nodes spent under each and what the
    /// search found there; when the search proved the root, those are the
    /// positions of its line.
    pub costs_by_ply: Vec<Vec<(A, u64, ProofValue)>>,
    /// Nodes expanded at each ply, and among them those under an
    /// assumption of unbounded resources.
    pub nodes_by_ply: Vec<(u64, u64)>,
}

#[derive(Clone, Copy)]
struct Entry {
    key: Hash256,
    value: ProofValue,
    /// For an unknown value, the depth that found nothing.
    depth: u16,
}

/// Direct-mapped and bounded: a collision loses an entry, never soundness.
/// What it holds are facts about positions, so it may serve one search
/// after another: a decision played from a proven line leaves the rest of
/// that line proven for the next.
pub struct ProofTable {
    entries: Vec<Option<Entry>>,
    /// The steps of every resource loop found so far, tried first wherever
    /// they are offered, in this search and the next.
    growth_steps: Vec<(u64, u32)>,
}

impl Default for ProofTable {
    fn default() -> Self {
        Self::new(1 << 16)
    }
}

impl ProofTable {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: vec![None; capacity.min(1 << 20)],
            growth_steps: Vec::new(),
        }
    }

    fn remove(&mut self, key: Hash256) {
        if let Some(slot) = self.slot(key)
            && self.entries[slot].is_some_and(|entry| entry.key == key)
        {
            self.entries[slot] = None;
        }
    }

    fn slot(&self, key: Hash256) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        let mixed = key.0.as_chunks::<8>().0.iter().fold(0_u64, |hash, chunk| {
            hash.rotate_left(13) ^ u64::from_le_bytes(*chunk)
        });
        let capacity = u64::try_from(self.entries.len()).expect("bounded table");
        Some(usize::try_from(mixed % capacity).expect("bounded slot"))
    }

    fn get(&self, key: Hash256) -> Option<Entry> {
        self.slot(key)
            .and_then(|slot| self.entries[slot])
            .filter(|entry| entry.key == key)
    }

    fn insert(&mut self, entry: Entry) {
        if let Some(slot) = self.slot(entry.key) {
            // A proven or refuted value is worth more than a depth.
            if let Some(held) = self.entries[slot]
                && held.key == entry.key
                && held.value != ProofValue::Unknown
            {
                return;
            }
            self.entries[slot] = Some(entry);
        }
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Proven,
    Refuted,
    Unknown,
    Interrupted,
}

const fn outcome_value(outcome: Outcome) -> ProofValue {
    match outcome {
        Outcome::Proven => ProofValue::Proven,
        Outcome::Refuted => ProofValue::Refuted,
        Outcome::Unknown | Outcome::Interrupted => ProofValue::Unknown,
    }
}

/// A value that depends on no position earlier on the line.
const UNTAINTED: usize = usize::MAX;
/// How many plies report what their edges cost.
const REPORTED_PLIES: usize = 16;
/// How far a line goes on below an assumption of unbounded resources.
const ASSUMED_DEPTH: u16 = 8;

struct Prover<'t, A> {
    perspective: PlayerId,
    limits: ProofLimits,
    stats: SearchStats,
    table: &'t mut ProofTable,
    /// The keys of the positions on the line being searched, root first.
    path: Vec<Hash256>,
    /// Who decided at each position on the line.
    actors: Vec<PlayerId>,
    /// Each position's resource loop witness, for the perspective's positions.
    witnesses: Vec<Option<(Hash256, Vec<u32>)>>,
    /// The loop step each position was reached by, if any.
    arrivals: Vec<Option<(u64, u32)>>,
    /// The steps of every resource loop found so far: what made resources once is
    /// tried first wherever it is offered, since a loop pays for the line
    /// that needs it.
    growth_steps: Vec<(u64, u32)>,
    /// Per ply, the replies that refuted a position there most recently: a
    /// reply that refuted one position often refutes its siblings, so it is
    /// tried first where it is available.
    killers: Vec<[Option<A>; 2]>,
    costs_by_ply: Vec<Vec<(A, u64, ProofValue)>>,
    nodes_by_ply: Vec<(u64, u64)>,
}

/// # Errors
/// Rejects invalid limits, broken adapter bounds and engine faults.
pub fn prove<P: SearchPosition + Clone>(
    root: &P,
    perspective: PlayerId,
    limits: ProofLimits,
) -> Result<ProofReport<P::Action>, SearchError<P::Error>> {
    let mut table = ProofTable::new(limits.table_entries);
    prove_with_table(root, perspective, limits, &mut table)
}

/// As [`prove`], reading and filling a table kept from earlier searches.
///
/// # Errors
/// As [`prove`].
pub fn prove_with_table<P: SearchPosition + Clone>(
    root: &P,
    perspective: PlayerId,
    limits: ProofLimits,
    table: &mut ProofTable,
) -> Result<ProofReport<P::Action>, SearchError<P::Error>> {
    if limits.max_nodes == 0
        || !(1..=256).contains(&limits.max_depth)
        || limits.work_per_transition == 0
        || !(1..=1024).contains(&limits.actions_per_node)
        || limits.table_entries > 1 << 20
    {
        return Err(SearchError::InvalidLimits);
    }
    let growth_steps = table.growth_steps.clone();
    let mut prover = Prover {
        perspective,
        limits,
        stats: SearchStats::default(),
        table,
        path: Vec::with_capacity(usize::from(limits.max_depth)),
        actors: Vec::with_capacity(usize::from(limits.max_depth)),
        witnesses: Vec::with_capacity(usize::from(limits.max_depth)),
        arrivals: Vec::with_capacity(usize::from(limits.max_depth)),
        growth_steps,
        killers: vec![[None, None]; usize::from(limits.max_depth) + 1],
        costs_by_ply: vec![Vec::new(); REPORTED_PLIES],
        nodes_by_ply: vec![(0, 0); usize::from(limits.max_depth) + 1],
    };
    let mut line = Vec::new();
    let (mut outcome, _) = prover.search(root, limits.max_depth, &mut line)?;
    if matches!(outcome, Outcome::Proven) && line.is_empty() && root.actor() == perspective {
        // The table already held the root: its line starts with the first
        // decision that reaches a position the table holds proven too, or
        // failing that, the root is searched again without its entry.
        line = prover.first_proven_step(root)?;
        if line.is_empty() {
            prover.table.remove(root.proof_key());
            outcome = prover.search(root, limits.max_depth, &mut line)?.0;
        }
    }
    let growth_steps = std::mem::take(&mut prover.growth_steps);
    prover.table.growth_steps = growth_steps;
    let (value, interrupted) = match outcome {
        Outcome::Proven => (ProofValue::Proven, false),
        Outcome::Refuted => (ProofValue::Refuted, false),
        Outcome::Unknown => (ProofValue::Unknown, false),
        Outcome::Interrupted => (ProofValue::Unknown, true),
    };
    if value != ProofValue::Proven {
        line.clear();
    }
    let stats = prover.stats;
    let costs_by_ply = prover.costs_by_ply;
    let nodes_by_ply = prover.nodes_by_ply;
    Ok(ProofReport {
        value,
        line,
        interrupted,
        stats,
        costs_by_ply,
        nodes_by_ply,
    })
}

impl<A: Clone + Eq> Prover<'_, A> {
    /// The outcome at `position` and the line index of the earliest position
    /// it depends on, when a loop back to one decided it.
    fn search<P: SearchPosition<Action = A>>(
        &mut self,
        position: &P,
        depth: u16,
        line: &mut Vec<P::Action>,
    ) -> Result<(Outcome, usize), SearchError<P::Error>> {
        if self.stats.nodes >= self.limits.max_nodes
            || self.limits.deadline.is_some_and(Deadline::passed)
        {
            return Ok((Outcome::Interrupted, UNTAINTED));
        }
        self.stats.nodes += 1;
        if let Some(score) = position.terminal_score(self.perspective) {
            return Ok((
                if score == SearchScore::WIN {
                    Outcome::Proven
                } else {
                    Outcome::Refuted
                },
                UNTAINTED,
            ));
        }
        let concrete = position.proof_key();
        if let Some(index) = self.path.iter().position(|held| *held == concrete) {
            self.stats.cycle_exclusions += 1;
            return Ok((Outcome::Refuted, index));
        }
        if depth == 0 {
            return Ok((Outcome::Unknown, UNTAINTED));
        }
        let witness = self.resource_loop_witness(position);
        let assumed = self.assume_resource_loop(position, witness.as_ref());
        // A win from unbounded resources is sought within a short horizon: the line from the
        // assumption is the finish, not another search, so it gets a short
        // depth, and a subtree the assumption does not finish costs little.
        let depth = if assumed.is_some() {
            depth.min(ASSUMED_DEPTH)
        } else {
            depth
        };
        let position = assumed.as_ref().unwrap_or(position);
        if assumed.is_some()
            && let Some(score) = position.terminal_score(self.perspective)
        {
            // The assumption alone may decide the position.
            return Ok((
                if score == SearchScore::WIN {
                    Outcome::Proven
                } else {
                    Outcome::Refuted
                },
                UNTAINTED,
            ));
        }
        let key = if assumed.is_some() {
            position.proof_key()
        } else {
            concrete
        };
        if let Some(entry) = self.table.get(key) {
            match entry.value {
                ProofValue::Proven => {
                    self.stats.cache_hits += 1;
                    return Ok((Outcome::Proven, UNTAINTED));
                }
                ProofValue::Refuted => {
                    self.stats.cache_hits += 1;
                    return Ok((Outcome::Refuted, UNTAINTED));
                }
                ProofValue::Unknown if entry.depth >= depth => {
                    self.stats.cache_hits += 1;
                    return Ok((Outcome::Unknown, UNTAINTED));
                }
                ProofValue::Unknown => {}
            }
        }
        let available = actions(position, self.limits.actions_per_node)?;
        let index = self.path.len();
        if let Some(count) = self.nodes_by_ply.get_mut(index) {
            count.0 += 1;
            if assumed.is_some() {
                count.1 += 1;
            }
        }
        self.path.push(key);
        self.actors.push(position.actor());
        self.witnesses.push(witness);
        self.arrivals.push(position.arrival());
        if let Some(costs) = self.costs_by_ply.get_mut(index) {
            costs.clear();
        }
        let searched = if position.actor() == self.perspective {
            self.any(position, &available, depth, line)
        } else {
            self.all(position, &available, depth, line)
        };
        self.path.pop();
        self.actors.pop();
        self.witnesses.pop();
        self.arrivals.pop();
        let (outcome, taint) = searched?;
        let value = match outcome {
            Outcome::Proven => ProofValue::Proven,
            Outcome::Refuted => ProofValue::Refuted,
            Outcome::Unknown => ProofValue::Unknown,
            Outcome::Interrupted => return Ok((Outcome::Interrupted, UNTAINTED)),
        };
        // A loop back to this position is answered here; one back to an
        // earlier position leaves a value that holds on this line only.
        if taint < index {
            return Ok((outcome, taint));
        }
        self.table.insert(Entry { key, value, depth });
        Ok((outcome, UNTAINTED))
    }

    /// The perspective decides: one proven reply proves the position; every
    /// reply refuted, from a complete set, refutes it.
    fn any<P: SearchPosition<Action = A>>(
        &mut self,
        position: &P,
        available: &SearchActions<P::Action>,
        depth: u16,
        line: &mut Vec<P::Action>,
    ) -> Result<(Outcome, usize), SearchError<P::Error>> {
        let mut unknown = !available.complete;
        let mut taint = UNTAINTED;
        let mut pending: Vec<&P::Action> = available.actions.iter().rev().collect();
        while let Some(action) = self.next_growth_first(position, &mut pending) {
            let Some(child) = self.expand(position, action)? else {
                unknown = true;
                continue;
            };
            let mark = line.len();
            line.push(action.clone());
            let before = self.stats.nodes;
            let (outcome, dependency) = self.search(&child, depth - 1, line)?;
            self.note_root_cost(action, before, outcome_value(outcome));
            match outcome {
                Outcome::Proven => return Ok((Outcome::Proven, UNTAINTED)),
                Outcome::Refuted => {}
                Outcome::Unknown => unknown = true,
                Outcome::Interrupted => return Ok((Outcome::Interrupted, UNTAINTED)),
            }
            taint = taint.min(dependency);
            line.truncate(mark);
        }
        Ok((
            if unknown {
                Outcome::Unknown
            } else {
                Outcome::Refuted
            },
            taint,
        ))
    }

    /// Someone else decides: one refuted reply refutes the position; every
    /// reply proven, from a complete set, proves it.
    fn all<P: SearchPosition<Action = A>>(
        &mut self,
        position: &P,
        available: &SearchActions<P::Action>,
        depth: u16,
        line: &mut Vec<P::Action>,
    ) -> Result<(Outcome, usize), SearchError<P::Error>> {
        let mut unknown = !available.complete;
        let mut taint = UNTAINTED;
        let mut proven_line: Option<Vec<P::Action>> = None;
        let ply = self
            .path
            .len()
            .saturating_sub(1)
            .min(self.killers.len() - 1);
        for action in self.ordered(&available.actions, ply) {
            let Some(child) = self.expand(position, &action)? else {
                unknown = true;
                continue;
            };
            let mark = line.len();
            line.push(action.clone());
            let (outcome, dependency) = self.search(&child, depth - 1, line)?;
            match outcome {
                Outcome::Proven => {
                    if proven_line.is_none() {
                        proven_line = Some(line[mark..].to_vec());
                    }
                }
                Outcome::Refuted => {
                    line.truncate(mark);
                    self.remember_killer(ply, action);
                    return Ok((Outcome::Refuted, dependency));
                }
                Outcome::Unknown => unknown = true,
                Outcome::Interrupted => return Ok((Outcome::Interrupted, UNTAINTED)),
            }
            taint = taint.min(dependency);
            line.truncate(mark);
        }
        if unknown {
            return Ok((Outcome::Unknown, taint));
        }
        if let Some(proven) = proven_line {
            line.extend(proven);
        }
        Ok((Outcome::Proven, UNTAINTED))
    }

    /// The perspective's first decision from a root the table holds proven:
    /// the first whose position is a win or held proven as well.
    fn first_proven_step<P: SearchPosition<Action = A>>(
        &mut self,
        root: &P,
    ) -> Result<Vec<A>, SearchError<P::Error>> {
        let available = actions(root, self.limits.actions_per_node)?;
        // In the position's own order: the edge ranked highest that reaches
        // a proven position, so a win at hand is taken before a loop step
        // that would pay for the same win later.
        for action in &available.actions {
            let Some(child) = self.expand(root, action)? else {
                continue;
            };
            let won = child.terminal_score(self.perspective) == Some(SearchScore::WIN)
                || self
                    .table
                    .get(child.proof_key())
                    .is_some_and(|entry| entry.value == ProofValue::Proven);
            if won {
                return Ok(vec![action.clone()]);
            }
        }
        Ok(Vec::new())
    }

    /// The next of the perspective's decisions to search, from `pending`
    /// held in reverse order: a step of a resource loop found so far when one is
    /// offered, otherwise the next in order. The step that reached this
    /// position is not put first again: a loop runs by turns, and stacking
    /// one step on itself is not the loop.
    fn next_growth_first<'a, P: SearchPosition<Action = A>>(
        &self,
        position: &P,
        pending: &mut Vec<&'a A>,
    ) -> Option<&'a A> {
        let arrival = position.arrival();
        if !self.growth_steps.is_empty()
            && let Some(index) = pending.iter().rposition(|action| {
                position
                    .loop_step_of(action)
                    .is_some_and(|step| self.growth_steps.contains(&step) && Some(step) != arrival)
            })
        {
            return Some(pending.remove(index));
        }
        pending.pop()
    }

    /// The witness of the perspective's resource loops at a position of its
    /// own.
    fn resource_loop_witness<P: SearchPosition<Action = A>>(
        &self,
        position: &P,
    ) -> Option<(Hash256, Vec<u32>)> {
        if position.actor() != self.perspective {
            return None;
        }
        position.resource_loop_witness(self.perspective)
    }

    /// The position under the assumption a resource loop on the line allows: an
    /// earlier position of the perspective's, reached from it by its own
    /// decisions alone, with the same board and a pool that only grew.
    fn assume_resource_loop<P: SearchPosition<Action = A>>(
        &mut self,
        position: &P,
        witness: Option<&(Hash256, Vec<u32>)>,
    ) -> Option<P> {
        let (board, pool) = witness?;
        let mut kinds = std::collections::BTreeSet::new();
        let mut start = None;
        for (index, earlier) in self.witnesses.iter().enumerate().rev() {
            if self.actors[index] != self.perspective {
                break;
            }
            let Some((earlier_board, earlier_pool)) = earlier else {
                continue;
            };
            if earlier_board != board
                || earlier_pool.len() != pool.len()
                || earlier_pool.iter().zip(pool).any(|(then, now)| then > now)
            {
                continue;
            }
            let mut grew = false;
            for (kind, (then, now)) in earlier_pool.iter().zip(pool).enumerate() {
                if now > then {
                    kinds.insert(kind);
                    grew = true;
                }
            }
            if grew {
                start = Some(index);
            }
        }
        let start = start?;
        // The loop's announcements: what led from the earlier position here.
        let steps: Vec<(u64, u32)> = self.arrivals[start + 1..]
            .iter()
            .copied()
            .chain(std::iter::once(position.arrival()))
            .flatten()
            .collect();
        let assumed = position.assume_unbounded_resources(
            self.perspective,
            &kinds.into_iter().collect::<Vec<_>>(),
            &steps,
        )?;
        for step in steps {
            if !self.growth_steps.contains(&step) {
                self.growth_steps.push(step);
            }
        }
        self.stats.planning_steps += 1;
        Some(assumed)
    }

    /// Remembers what an edge at one of the first plies cost.
    fn note_root_cost(&mut self, action: &A, before: u64, value: ProofValue) {
        let ply = self.path.len() - 1;
        if let Some(costs) = self.costs_by_ply.get_mut(ply) {
            costs.push((action.clone(), self.stats.nodes - before, value));
        }
    }

    /// The replies at `ply` with this ply's killers first, in their order.
    fn ordered(&self, actions: &[A], ply: usize) -> Vec<A> {
        let killers = self.killers[ply].iter().flatten().collect::<Vec<_>>();
        let mut ordered = Vec::with_capacity(actions.len());
        for killer in &killers {
            if actions.contains(killer) {
                ordered.push((*killer).clone());
            }
        }
        for action in actions {
            if !killers.contains(&action) {
                ordered.push(action.clone());
            }
        }
        ordered
    }

    fn remember_killer(&mut self, ply: usize, action: A) {
        let killers = &mut self.killers[ply];
        if killers[0].as_ref() == Some(&action) {
            return;
        }
        killers[1] = killers[0].take();
        killers[0] = Some(action);
    }

    fn expand<P: SearchPosition<Action = A>>(
        &mut self,
        position: &P,
        action: &P::Action,
    ) -> Result<Option<P>, SearchError<P::Error>> {
        let result = position
            .fork_after(action, self.limits.work_per_transition)
            .map_err(SearchError::Position)?;
        self.stats.transitions += 1;
        Ok(match result {
            SearchTransition::Complete {
                position,
                work_used,
                ..
            } => {
                self.stats.rules_work += u64::from(work_used);
                Some(position)
            }
            // A proof that cannot take an edge has not disproved
            // anything, so an illegal one is as inconclusive as a work
            // limit: neither proves nor refutes, and the caller reads it
            // as a line it could not finish.
            SearchTransition::WorkLimit { work_used } | SearchTransition::Illegal { work_used } => {
                self.stats.rules_work += u64::from(work_used);
                None
            }
        })
    }
}

fn actions<P: SearchPosition>(
    position: &P,
    limit: usize,
) -> Result<SearchActions<P::Action>, SearchError<P::Error>> {
    let actions = position
        .legal_actions(limit)
        .map_err(SearchError::Position)?;
    if actions.actions.is_empty() {
        return Err(SearchError::NoLegalActions);
    }
    if actions.actions.len() > limit {
        return Err(SearchError::ActionLimitViolation);
    }
    Ok(actions)
}
