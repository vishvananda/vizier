//! Mana quantity bounds for exact-size plans that can include paid production.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::{ManaRequirement, ManaUnit, PaymentOption, PlanRequest};
use vizier_core::ObjectId;

pub(super) struct Capacity {
    needed: i128,
    /// Best net production per source, from highest to lowest.
    sources: Vec<(ObjectId, i128)>,
}

impl Capacity {
    pub(super) fn new(request: &PlanRequest<'_>, available: &[PaymentOption]) -> Option<Self> {
        if request.unlimited_mana != super::super::mana::UnlimitedMana::default()
            || available
                .iter()
                .all(|option| option.requirements.is_empty())
        {
            return None;
        }

        let mut sources = BTreeMap::<ObjectId, i128>::new();
        for option in available {
            let production = mana_quantity(&option.produced) - cost_quantity(&option.requirements);
            sources
                .entry(option.activation.source)
                .and_modify(|best| *best = (*best).max(production))
                .or_insert(production);
        }
        let mut sources = sources.into_iter().collect::<Vec<_>>();
        sources.sort_unstable_by_key(|&(_, production)| Reverse(production));
        Some(Self {
            needed: cost_quantity(request.requirements) - mana_quantity(request.base_pool),
            sources,
        })
    }

    /// Below this production, even the best other sources cannot complete an
    /// exact-size plan. This ignores colors and restrictions to stay optimistic.
    fn minimum_production(&self, count: usize) -> Option<i128> {
        let best = &self.sources[..count];
        let maximum = best.iter().map(|&(_, production)| production).sum::<i128>();
        (maximum >= self.needed).then(|| {
            let minimum = best.last().map_or(0, |&(_, production)| production);
            self.needed - (maximum - minimum)
        })
    }
}

/// The fewest sources whose best production can cover the cost. More than the
/// number of sources when no set of them can. Colors and restrictions are not
/// read, so the answer stays optimistic.
pub(super) fn least_count(request: &PlanRequest<'_>, available: &[PaymentOption]) -> usize {
    if request.unlimited_mana != super::super::mana::UnlimitedMana::default() {
        return 0;
    }
    let mut sources = BTreeMap::<ObjectId, i128>::new();
    for option in available {
        let production = mana_quantity(&option.produced) - cost_quantity(&option.requirements);
        sources
            .entry(option.activation.source)
            .and_modify(|best| *best = (*best).max(production))
            .or_insert(production);
    }
    let mut productions = sources.into_values().collect::<Vec<_>>();
    productions.sort_unstable_by_key(|&production| Reverse(production));
    let needed = cost_quantity(request.requirements) - mana_quantity(request.base_pool);
    let mut made = 0;
    let mut count = 0;
    while made < needed {
        let Some(&production) = productions.get(count) else {
            return productions.len() + 1;
        };
        made += production;
        count += 1;
    }
    count
}

pub(super) fn options_for_count(
    capacity: Option<&Capacity>,
    count: usize,
    available: &[PaymentOption],
    sources: &[ObjectId],
) -> Option<(Vec<PaymentOption>, Vec<ObjectId>)> {
    let Some(capacity) = capacity else {
        return Some((available.to_vec(), sources.to_vec()));
    };
    let minimum = capacity.minimum_production(count)?;
    let insufficient = capacity
        .sources
        .iter()
        .filter(|&&(_, production)| production < minimum)
        .map(|&(source, _)| source)
        .collect::<Vec<_>>();
    let options = available
        .iter()
        .filter(|option| !insufficient.contains(&option.activation.source))
        .cloned()
        .collect();
    let sources = sources
        .iter()
        .copied()
        .filter(|source| !insufficient.contains(source))
        .collect();
    Some((options, sources))
}

fn cost_quantity(requirements: &[ManaRequirement]) -> i128 {
    requirements
        .iter()
        .map(|requirement| {
            i128::from(super::super::payment_requirement::requirement_amount(*requirement).get())
        })
        .sum()
}

pub(super) fn mana_quantity(pool: &[ManaUnit]) -> i128 {
    pool.iter().map(|unit| i128::from(unit.amount.get())).sum()
}
