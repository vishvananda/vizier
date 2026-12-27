//! Magic's capability proofs and ranking surround common free-source traversal.
use super::{ManaAbilityActivation, ManaUnit, PaymentOption, PlanRequest};
use vizier_core::ObjectId;
use vizier_engine::{
    producer_optimization::OptimizedRules,
    producer_plan::{FreeProductionRules, ProductionRules},
};

pub(super) struct Rules<'search, 'request> {
    request: &'search PlanRequest<'request>,
    pub(super) candidates: Vec<(Vec<ManaAbilityActivation>, crate::state::PaymentRecord)>,
}
impl<'search, 'request> Rules<'search, 'request> {
    pub(super) fn new(request: &'search PlanRequest<'request>) -> Self {
        Self {
            request,
            candidates: Vec::new(),
        }
    }
}
impl ProductionRules for Rules<'_, '_> {
    type Source = ObjectId;
    type Activation = PaymentOption;
    type Unit = ManaUnit;
    type Payment = crate::state::PaymentRecord;

    fn source(&self, option: &PaymentOption) -> ObjectId {
        option.activation.source
    }
    fn pay_activation(&self, option: &PaymentOption, pool: &[ManaUnit]) -> Option<Vec<ManaUnit>> {
        self.is_free(option).then(|| pool.to_vec())
    }
    fn produced<'a>(&self, option: &'a PaymentOption) -> &'a [ManaUnit] {
        &option.produced
    }
    fn finish(&self, pool: &[ManaUnit]) -> Option<Self::Payment> {
        super::super::mana::spend_mana(
            pool,
            self.request.requirements,
            &self.request.spend_kind,
            self.request.permissions,
            self.request.unlimited_mana,
        )
        .map(|payment| payment.record)
    }
}
impl FreeProductionRules for Rules<'_, '_> {
    fn is_free(&self, option: &PaymentOption) -> bool {
        option.requirements.is_empty()
    }
}
impl OptimizedRules for Rules<'_, '_> {
    type Order = ObjectId;
    fn penalty(&self, option: &PaymentOption) -> u64 {
        option.life_loss
    }
    fn order_key(&self, activation: &PaymentOption) -> ObjectId {
        activation.activation.source
    }
    fn candidate(&mut self, chosen: &[PaymentOption], record: Self::Payment) {
        let mut plan = self.request.selected.to_vec();
        plan.extend(chosen.iter().flat_map(super::PaymentOption::activations));
        self.candidates
            .push((super::completed_sources(plan, &record), record));
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_payment_candidate();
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
