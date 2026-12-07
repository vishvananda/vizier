//! What a game's searches have already worked out about its positions,
//! filed under their transposition keys.
//!
//! Most of a search is work the game has already done: on a real game 62 to
//! 64% of the enumerations, expansions and keys a search computes repeat,
//! by transposition key, one the same game computed before, since the next
//! decision's search reads much of the tree the last one did, and iterative
//! deepening reads the last iteration's. Keeping the positions themselves
//! costs a few hundred kilobytes each; the facts a position yields are a
//! few bytes, and those are what is kept here.
//!
//! A transposition key names a position for every rule and every legal
//! continuation, whatever route reached it, so a fact filed under one is
//! never wrong for a position it has not seen, only absent. Unit tests and
//! the `search-verification` feature recompute every fact read back and
//! require it equal.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use vizier_core::{Hash256, PlayerId};

use crate::SimulationDecision;

/// Whether each fact read back is recomputed and compared.
pub(super) const VERIFY: bool = cfg!(any(test, feature = "search-verification"));

/// Entries past which a table starts over, a bound on what a long game
/// retains. An entry is a decision and a few numbers.
const LIMIT: usize = 1 << 17;

/// The memo a game's searches share; see the module documentation. Pass the
/// same one to every root of one game, or none, and each search starts
/// with its own.
pub type SearchMemo = Arc<Mutex<MemoTables>>;

/// Where a decision was taken from, for the key it reaches: the position's
/// key, and whether the search counts its horizon in steps, which decides
/// where the forced continuation after the decision stops. Handles are
/// issued in an order the key keeps, so one decision from two positions
/// under one key names the same cards.
pub(super) type Origin = (Hash256, bool);

/// Where a decision led: the key it reached, the rules work it took, the
/// horizon it cost and the loop step it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Reached {
    pub key: Hash256,
    pub work_used: u32,
    pub horizon_cost: u16,
    pub arrival: Option<(u64, u32)>,
}

/// What a search asks a position before it needs the position itself:
/// whose move it is, whether the game is over and who won, whether a
/// horizon may stop there, and the actions it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Facts {
    pub actor: PlayerId,
    pub winners: Option<Vec<PlayerId>>,
    pub horizon: bool,
    /// The actions offered under a bound, all or only the quiescent ones.
    pub actions: BTreeMap<(usize, bool), Arc<Offered>>,
}

/// The actions a position offers under one bound, as a search reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Offered {
    pub actions: Vec<SimulationDecision>,
    pub complete: bool,
    pub enumeration_complete: bool,
}

#[derive(Default)]
pub struct MemoTables {
    /// What an announcement comes to once it resolves, by the position it
    /// announced into and the decision.
    ///
    /// Ordering the edges settles each announcement, passing until the
    /// stack resolves, and that was the largest single cost of a search:
    /// 29% of it on an ordinary Shandalar board and 64% on a wide one. It
    /// is filed under the announcing position's key -- the one the search's
    /// table computes anyway -- rather than a key computed for each edge,
    /// which cost as much as the settles the memo saved.
    settled: HashMap<Hash256, BTreeMap<SimulationDecision, Option<i64>>>,
    /// The key a decision reaches, by where it was taken from: see
    /// [`Origin`].
    ///
    /// The key labels and hashes the whole state, a quarter of a real node,
    /// and 64% of the keys a game's searches computed were computed before.
    reached: HashMap<Origin, BTreeMap<SimulationDecision, Reached>>,
    /// What each position yields a search, by its key: see [`Facts`]. With
    /// the key a decision reaches, this is what lets a search visit a
    /// position again without building it.
    facts: HashMap<Hash256, Facts>,
    /// Leaf values, by the position's key, the perspective and the
    /// evaluator's [`super::SearchEvaluator::memo_tag`].
    values: HashMap<(Hash256, PlayerId, Hash256), super::SearchScore>,
    /// Leaf values read back rather than evaluated.
    values_read_back: u64,
    /// Keys read back rather than computed.
    keys_read_back: u64,
}

impl MemoTables {
    pub(super) fn settled(
        &self,
        key: Hash256,
        decision: &SimulationDecision,
    ) -> Option<&Option<i64>> {
        self.settled.get(&key)?.get(decision)
    }

    pub(super) fn settle(
        &mut self,
        key: Hash256,
        decision: &SimulationDecision,
        found: Option<i64>,
    ) {
        if self.settled.len() >= LIMIT {
            self.settled.clear();
        }
        self.settled
            .entry(key)
            .or_default()
            .insert(decision.clone(), found);
    }

    pub(super) fn reached(
        &mut self,
        from: Origin,
        decision: &SimulationDecision,
    ) -> Option<Reached> {
        let found = self.reached.get(&from)?.get(decision).copied();
        self.keys_read_back += u64::from(found.is_some());
        found
    }

    /// How many keys this memo has handed back instead of a search
    /// computing them.
    #[must_use]
    pub const fn keys_read_back(&self) -> u64 {
        self.keys_read_back
    }

    pub(super) fn reach(&mut self, from: Origin, decision: &SimulationDecision, reached: Reached) {
        if self.reached.len() >= LIMIT {
            self.reached.clear();
        }
        self.reached
            .entry(from)
            .or_default()
            .insert(decision.clone(), reached);
    }

    pub(super) fn value(
        &mut self,
        key: (Hash256, PlayerId, Hash256),
    ) -> Option<super::SearchScore> {
        let found = self.values.get(&key).copied();
        self.values_read_back += u64::from(found.is_some());
        found
    }

    /// How many leaf values this memo has handed back instead of a search
    /// building the leaf and evaluating it.
    #[must_use]
    pub const fn values_read_back(&self) -> u64 {
        self.values_read_back
    }

    pub(super) fn value_of(
        &mut self,
        key: (Hash256, PlayerId, Hash256),
        value: super::SearchScore,
    ) {
        if self.values.len() >= LIMIT {
            self.values.clear();
        }
        self.values.insert(key, value);
    }

    pub(super) fn facts(&self, key: Hash256) -> Option<&Facts> {
        self.facts.get(&key)
    }

    /// Files what a position yields under its key, keeping the actions
    /// already filed there.
    pub(super) fn file(&mut self, key: Hash256, facts: Facts) {
        if self.facts.len() >= LIMIT {
            self.facts.clear();
        }
        self.facts.entry(key).or_insert(facts);
    }

    /// Files the actions a position offers under one bound, once its other
    /// facts are filed.
    pub(super) fn offer(&mut self, key: Hash256, bound: (usize, bool), offered: Arc<Offered>) {
        if let Some(facts) = self.facts.get_mut(&key) {
            facts.actions.entry(bound).or_insert(offered);
        }
    }
}
