//! Magic's resource and candidate hooks for common producer traversal.
use super::{ManaAbilityActivation, ManaUnit, PaymentOption, PaymentPlanSearch};
use vizier_core::ObjectId;
use vizier_engine::producer_plan::{ProductionRules, SearchConfig, SearchRules};

impl PaymentPlanSearch<'_, '_> {
    pub(super) fn collect(&mut self, count: usize, pool: &[ManaUnit]) -> bool {
        let config = SearchConfig {
            activation_count: count,
            order_sensitive: self.order_sensitive,
            penalty_ceiling: self.life_loss_ceiling,
            visit_limit: self.visit_limit,
        };
        let excluded = self
            .selected
            .iter()
            .map(|item| item.source)
            .collect::<Vec<_>>();
        let mut visited = self.visited;
        let complete =
            vizier_engine::producer_plan::search(self, config, &excluded, pool, &mut visited);
        self.visited = visited;
        complete
    }
}
impl ProductionRules for PaymentPlanSearch<'_, '_> {
    type Source = ObjectId;
    type Activation = PaymentOption;
    type Unit = ManaUnit;
    type Payment = crate::state::PaymentRecord;

    fn source(&self, option: &PaymentOption) -> ObjectId {
        option.activation.source
    }
    fn pay_activation(&self, option: &PaymentOption, pool: &[ManaUnit]) -> Option<Vec<ManaUnit>> {
        if option.requirements.is_empty() {
            return Some(pool.to_vec());
        }
        super::super::mana::spend_mana(
            pool,
            &option.requirements,
            &option.spend_kind,
            self.activation_permissions,
            self.unlimited_mana,
        )
        .map(|payment| payment.remaining)
    }
    fn produced<'a>(&self, option: &'a PaymentOption) -> &'a [ManaUnit] {
        &option.produced
    }
    fn finish(&self, pool: &[ManaUnit]) -> Option<Self::Payment> {
        super::super::mana::spend_mana(
            pool,
            self.requirements,
            &self.spend_kind,
            self.permissions,
            self.unlimited_mana,
        )
        .map(|payment| payment.record)
    }
}
impl SearchRules for PaymentPlanSearch<'_, '_> {
    fn sources(&self) -> &[ObjectId] {
        &self.sources
    }
    fn options(&self, source: &ObjectId) -> Vec<PaymentOption> {
        self.available
            .iter()
            .filter(|option| option.activation.source == *source)
            .cloned()
            .collect()
    }
    fn penalty(&self, option: &PaymentOption) -> u64 {
        option.life_loss
    }
    fn admits(&self, chosen: &[PaymentOption], option: &PaymentOption) -> bool {
        self.symmetry.is_none_or(|symmetry| {
            symmetry.admits(&self.available, self.order_sensitive, chosen, option)
        })
    }
    /// One more unit of mana covers at most one more unit of the cost, and
    /// mana spent on an activation covers none. The best production of the
    /// remaining activations is therefore an upper bound.
    fn may_finish(&self, pool: &[ManaUnit], remaining: usize) -> bool {
        let Some(allocation) = super::super::mana::allocate_mana(
            pool,
            self.requirements,
            &self.spend_kind,
            self.permissions,
            self.unlimited_mana,
        ) else {
            return true;
        };
        let best = self
            .available
            .iter()
            .map(|option| super::capacity::mana_quantity(&option.produced))
            .max()
            .unwrap_or_default();
        let unpaid = allocation
            .unpaid
            .iter()
            .map(|amount| i128::from(*amount))
            .sum::<i128>();
        i128::try_from(remaining)
            .ok()
            .and_then(|remaining| best.checked_mul(remaining))
            .is_none_or(|produced| unpaid <= produced)
    }
    fn candidate(&mut self, chosen: &[PaymentOption], record: Self::Payment) {
        if self.life_budget.is_some_and(|budget| {
            chosen
                .iter()
                .map(|option| u64::from(option.life_cost))
                .sum::<u64>()
                > budget
        }) {
            return;
        }
        if self.required_taps.iter().any(|source| {
            !chosen
                .iter()
                .any(|option| option.activation.source == *source)
        }) {
            return;
        }
        let mut plan: Vec<ManaAbilityActivation> = self.selected.to_vec();
        plan.extend(chosen.iter().flat_map(super::PaymentOption::activations));
        let plan = super::completed_sources(plan, &record);
        if self
            .counted
            .as_mut()
            .is_some_and(|counted| !counted.admits(&plan))
        {
            return;
        }
        self.candidates.push((plan, record));
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_payment_candidate();
    }
    fn stop(&self) -> bool {
        self.stop_after_first && !self.candidates.is_empty()
    }
    fn visit(&mut self, depth: usize, exhausted: bool) {
        let _ = (depth, exhausted);
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            crate::state::profile::record_payment_node();
            crate::state::profile::record_payment_depth(depth);
            if exhausted {
                crate::state::profile::record_payment_limit_exhaustion();
            }
        }
    }
}
