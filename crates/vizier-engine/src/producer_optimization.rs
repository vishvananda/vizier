//! Bounded traversal of game-proven equivalent free producers.
//!
//! Games prove output/restriction/rider equivalence before supplying rows. This
//! module validates free production, source identity, dimensions and penalties;
//! it owns option symmetry, group multiplicities, budgets and materialization.
use crate::producer_plan::{FreeProductionRules, materialize_free, produce};

pub trait OptimizedRules: FreeProductionRules {
    type Order: Ord;
    fn penalty(&self, activation: &Self::Activation) -> u64;
    fn candidate(&mut self, chosen: &[Self::Activation], payment: Self::Payment);
    fn visit(&mut self, depth: usize, exhausted: bool);
    /// Canonical production order; the kernel sorts without changing membership.
    fn order_key(&self, activation: &Self::Activation) -> Self::Order;
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub penalty_ceiling: u64,
    pub visit_limit: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub visited: usize,
    /// Fixed-group leaves, including those that cannot pay the final cost.
    pub combinations: usize,
}
impl Progress {
    fn visit<R: OptimizedRules>(&mut self, rules: &mut R, limits: Limits, depth: usize) -> bool {
        let Some(visited) = self.visited.checked_add(1) else {
            rules.visit(depth, true);
            return false;
        };
        self.visited = visited;
        let exhausted = limits.visit_limit.is_some_and(|limit| visited > limit);
        rules.visit(depth, exhausted);
        !exhausted
    }
}

/// Each row is one distinct source, with options in the same capability order.
/// Only nondecreasing option-index sequences need visiting for equivalent rows.
/// Returns false on invalid structure, overflow or a truncated search. Individual
/// candidates remain valid; a caller must not rank a truncated set as complete.
pub fn equivalent<R: OptimizedRules>(
    rules: &mut R,
    rows: &[Vec<R::Activation>],
    pool: &[R::Unit],
    limits: Limits,
    progress: &mut Progress,
) -> bool {
    if !valid_equivalent(rules, rows) {
        return false;
    }
    Equivalent {
        rules,
        rows,
        limits,
        progress,
    }
    .collect(0, 0, &mut Vec::new(), pool, 0)
}

fn valid_equivalent<R: OptimizedRules>(rules: &R, rows: &[Vec<R::Activation>]) -> bool {
    let mut sources = Vec::new();
    for row in rows {
        let Some(first) = row.first() else {
            return false;
        };
        let source = rules.source(first);
        if sources.contains(&source) || row.len() != rows[0].len() {
            return false;
        }
        for (option, expected) in row.iter().zip(&rows[0]) {
            if !rules.is_free(option)
                || rules.source(option) != source
                || rules.penalty(option) != rules.penalty(expected)
            {
                return false;
            }
        }
        sources.push(source);
    }
    true
}

struct Equivalent<'a, R: OptimizedRules> {
    rules: &'a mut R,
    rows: &'a [Vec<R::Activation>],
    limits: Limits,
    progress: &'a mut Progress,
}
impl<R: OptimizedRules> Equivalent<'_, R> {
    fn collect(
        &mut self,
        source: usize,
        first_option: usize,
        chosen: &mut Vec<R::Activation>,
        pool: &[R::Unit],
        penalty: u64,
    ) -> bool {
        if !self.progress.visit(self.rules, self.limits, chosen.len()) {
            return false;
        }
        if source == self.rows.len() {
            if let Some(payment) = self.rules.finish(pool) {
                self.rules.candidate(chosen, payment);
            }
            return true;
        }
        for index in first_option..self.rows[source].len() {
            let option = self.rows[source][index].clone();
            let Some(next_penalty) = penalty.checked_add(self.rules.penalty(&option)) else {
                return false;
            };
            if next_penalty > self.limits.penalty_ceiling {
                continue;
            }
            let Some(next_pool) = produce(self.rules, &option, pool) else {
                return false;
            };
            chosen.push(option);
            let complete = self.collect(source + 1, index, chosen, &next_pool, next_penalty);
            chosen.pop();
            if !complete {
                return false;
            }
        }
        true
    }
}

#[path = "producer_groups.rs"]
mod grouped;
pub use grouped::{GroupConfig, fixed_groups};

#[cfg(test)]
#[path = "producer_optimization_tests.rs"]
mod tests;
