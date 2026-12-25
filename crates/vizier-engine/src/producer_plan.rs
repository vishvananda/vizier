//! Read-only producer execution and bounded source-plan traversal.
//!
//! Games supply production costs, outputs and final resource spending. Source
//! identity, activation ordering and traversal limits are enforced here. A
//! successful plan is still a proposal; the game commits its own journal.

pub trait ProductionRules {
    type Source: Clone + Eq;
    type Activation: Clone;
    type Unit: Clone;
    type Payment;

    fn source(&self, activation: &Self::Activation) -> Self::Source;
    /// Pay activation costs from the current prospective pool, before output.
    fn pay_activation(
        &self,
        activation: &Self::Activation,
        pool: &[Self::Unit],
    ) -> Option<Vec<Self::Unit>>;
    fn produced<'a>(&self, activation: &'a Self::Activation) -> &'a [Self::Unit];
    fn finish(&self, pool: &[Self::Unit]) -> Option<Self::Payment>;
}

/// Pay the activation before adding output; failed costs produce nothing.
#[must_use]
pub fn produce<R: ProductionRules>(
    rules: &R,
    activation: &R::Activation,
    pool: &[R::Unit],
) -> Option<Vec<R::Unit>> {
    let mut next = rules.pay_activation(activation, pool)?;
    next.extend_from_slice(rules.produced(activation));
    Some(next)
}

/// Materialize an optimizer's selected plan through the same production hooks
/// as exhaustive traversal. A source can occur only once, including exclusions
/// already represented by the base pool. Inputs remain unchanged on refusal.
#[must_use]
pub fn materialize<R: ProductionRules>(
    rules: &R,
    base_pool: &[R::Unit],
    excluded: &[R::Source],
    activations: &[R::Activation],
) -> Option<R::Payment> {
    let mut used = excluded.to_vec();
    let mut pool = base_pool.to_vec();
    for activation in activations {
        let source = rules.source(activation);
        if used.contains(&source) {
            return None;
        }
        used.push(source);
        pool = produce(rules, activation, &pool)?;
    }
    rules.finish(&pool)
}

/// Evidence supplied by the game that production needs no activation payment.
pub trait FreeProductionRules: ProductionRules {
    fn is_free(&self, activation: &Self::Activation) -> bool;
}

/// Materialize a free-production plan with one pool copy. Reject paid, repeated
/// or excluded sources before collecting output or attempting final payment.
#[must_use]
pub fn materialize_free<R: FreeProductionRules>(
    rules: &R,
    base_pool: &[R::Unit],
    excluded: &[R::Source],
    activations: &[R::Activation],
) -> Option<R::Payment> {
    let mut used = excluded.to_vec();
    for activation in activations {
        let source = rules.source(activation);
        if !rules.is_free(activation) || used.contains(&source) {
            return None;
        }
        used.push(source);
    }
    let mut pool = base_pool.to_vec();
    for activation in activations {
        pool.extend_from_slice(rules.produced(activation));
    }
    rules.finish(&pool)
}

pub trait SearchRules: ProductionRules {
    fn sources(&self) -> &[Self::Source];
    /// Options retain game-defined preference order.
    fn options(&self, source: &Self::Source) -> Vec<Self::Activation>;
    fn penalty(&self, activation: &Self::Activation) -> u64;
    /// Whether `activation` may follow `chosen`. A game with interchangeable
    /// sources accepts one naming of each selection, so that the search visits
    /// multisets of their options instead of every sequence.
    fn admits(&self, _chosen: &[Self::Activation], _activation: &Self::Activation) -> bool {
        true
    }
    /// Whether `remaining` more activations can still complete a payment from
    /// `pool`. A game may answer no only when no choice of them can, so that
    /// the search leaves a branch early and never loses a plan.
    fn may_finish(&self, _pool: &[Self::Unit], _remaining: usize) -> bool {
        true
    }
    fn candidate(&mut self, chosen: &[Self::Activation], payment: Self::Payment);
    fn stop(&self) -> bool;
    fn visit(&mut self, depth: usize, exhausted: bool);
}

#[derive(Debug, Clone, Copy)]
pub struct SearchConfig {
    pub activation_count: usize,
    pub order_sensitive: bool,
    pub penalty_ceiling: u64,
    pub visit_limit: Option<usize>,
}

/// Collect exact-size source plans. Returns false on budget or penalty overflow,
/// never treating a truncated candidate set as an exhaustive result. A caller
/// asking only for existence may stop through `SearchRules::stop`.
pub fn search<R: SearchRules>(
    rules: &mut R,
    config: SearchConfig,
    excluded: &[R::Source],
    pool: &[R::Unit],
    visited: &mut usize,
) -> bool {
    Traversal {
        rules,
        config,
        excluded,
        visited,
    }
    .collect(config.activation_count, 0, &mut Vec::new(), pool, 0)
}

struct Traversal<'a, R: SearchRules> {
    rules: &'a mut R,
    config: SearchConfig,
    excluded: &'a [R::Source],
    visited: &'a mut usize,
}
impl<R: SearchRules> Traversal<'_, R> {
    fn collect(
        &mut self,
        remaining: usize,
        start: usize,
        chosen: &mut Vec<R::Activation>,
        pool: &[R::Unit],
        penalty: u64,
    ) -> bool {
        let Some(visited) = self.visited.checked_add(1) else {
            self.rules.visit(chosen.len(), true);
            return false;
        };
        *self.visited = visited;
        let exhausted = self.config.visit_limit.is_some_and(|limit| visited > limit);
        self.rules.visit(chosen.len(), exhausted);
        if exhausted {
            return false;
        }
        if remaining == 0 {
            if let Some(payment) = self.rules.finish(pool) {
                self.rules.candidate(chosen, payment);
            }
            return true;
        }
        if !self.rules.may_finish(pool, remaining) {
            return true;
        }
        let first = if self.config.order_sensitive {
            0
        } else {
            start
        };
        for index in first..self.rules.sources().len() {
            let source = self.rules.sources()[index].clone();
            if self.excluded.contains(&source)
                || chosen.iter().any(|item| self.rules.source(item) == source)
            {
                continue;
            }
            for activation in self.rules.options(&source) {
                if self.rules.source(&activation) != source {
                    return false;
                }
                let Some(next_penalty) = penalty.checked_add(self.rules.penalty(&activation))
                else {
                    return false;
                };
                if next_penalty > self.config.penalty_ceiling
                    || !self.rules.admits(chosen, &activation)
                {
                    continue;
                }
                let Some(next_pool) = produce(self.rules, &activation, pool) else {
                    continue;
                };
                chosen.push(activation);
                let complete =
                    self.collect(remaining - 1, index + 1, chosen, &next_pool, next_penalty);
                chosen.pop();
                if !complete {
                    return false;
                }
                if self.rules.stop() {
                    return true;
                }
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "producer_plan_tests.rs"]
mod tests;
