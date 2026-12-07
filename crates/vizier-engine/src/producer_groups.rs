use super::{Limits, OptimizedRules, Progress, materialize_free};

#[derive(Debug, Clone, Copy)]
pub struct GroupConfig {
    pub activation_count: usize,
    pub limits: Limits,
}

/// Rows are groups of equivalent fixed-output sources, in preference order.
/// Enumerate feasible prefix lengths rather than all individual source subsets.
/// Game hooks retain equivalence proof and canonical production order.
pub fn fixed_groups<R: OptimizedRules>(
    rules: &mut R,
    groups: &[Vec<R::Activation>],
    pool: &[R::Unit],
    config: GroupConfig,
    progress: &mut Progress,
) -> bool {
    if !valid_groups(rules, groups) {
        return false;
    }
    Traversal {
        rules,
        groups,
        pool,
        limits: config.limits,
        progress,
    }
    .collect(0, config.activation_count, &mut Vec::new(), 0)
}

fn valid_groups<R: OptimizedRules>(rules: &R, groups: &[Vec<R::Activation>]) -> bool {
    let mut sources = Vec::new();
    for group in groups {
        let Some(first) = group.first() else {
            return false;
        };
        let penalty = rules.penalty(first);
        for member in group {
            let source = rules.source(member);
            if !rules.is_free(member)
                || sources.contains(&source)
                || rules.penalty(member) != penalty
            {
                return false;
            }
            sources.push(source);
        }
    }
    true
}

struct Traversal<'a, R: OptimizedRules> {
    rules: &'a mut R,
    groups: &'a [Vec<R::Activation>],
    pool: &'a [R::Unit],
    limits: Limits,
    progress: &'a mut Progress,
}
impl<R: OptimizedRules> Traversal<'_, R> {
    fn collect(
        &mut self,
        group: usize,
        remaining: usize,
        chosen: &mut Vec<R::Activation>,
        penalty: u64,
    ) -> bool {
        if !self.progress.visit(self.rules, self.limits, chosen.len()) {
            return false;
        }
        if group == self.groups.len() {
            return remaining != 0 || self.record(chosen);
        }
        let Some(later_capacity) = self.groups[group + 1..]
            .iter()
            .try_fold(0_usize, |sum, group| sum.checked_add(group.len()))
        else {
            return false;
        };
        let members = &self.groups[group];
        let start = chosen.len();
        for count in remaining.saturating_sub(later_capacity)..=remaining.min(members.len()) {
            let Some(next_penalty) = u64::try_from(count)
                .ok()
                .and_then(|count| self.rules.penalty(&members[0]).checked_mul(count))
                .and_then(|cost| penalty.checked_add(cost))
            else {
                return false;
            };
            if next_penalty > self.limits.penalty_ceiling {
                continue;
            }
            chosen.extend_from_slice(&members[..count]);
            let complete = self.collect(group + 1, remaining - count, chosen, next_penalty);
            chosen.truncate(start);
            if !complete {
                return false;
            }
        }
        true
    }
    fn record(&mut self, chosen: &[R::Activation]) -> bool {
        let Some(combinations) = self.progress.combinations.checked_add(1) else {
            return false;
        };
        self.progress.combinations = combinations;
        let mut ordered = chosen.to_vec();
        ordered.sort_unstable_by_key(|activation| self.rules.order_key(activation));
        if let Some(payment) = materialize_free(self.rules, self.pool, &[], &ordered) {
            self.rules.candidate(&ordered, payment);
        }
        true
    }
}
