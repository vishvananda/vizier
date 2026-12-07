use super::{
    CostComponent, CostComponentKind, CostStage, LockedCost, ManaRequirement, PaymentRecord,
    hash_color, hash_mana_kind, hash_option_u32, hash_rules_source,
};
use crate::state::hash_key::StateHasher;

pub(in crate::state) fn hash_locked_cost<H: StateHasher>(hash: &mut H, value: &LockedCost) {
    hash.u64(
        value
            .alternatives
            .len()
            .try_into()
            .expect("alternative count"),
    );
    for alternative in &value.alternatives {
        hash.u32(u32::from(alternative.id));
        hash_cost_components(hash, &alternative.components);
        hash_rules_source(hash, &alternative.source);
    }
    hash_option_u32(hash, value.selected_alternative.map(u32::from));
    hash_cost_components(hash, &value.components);
    hash_cost_adjustments(hash, &value.additions);
    hash_cost_adjustments(hash, &value.increases);
    hash_cost_adjustments(hash, &value.reductions);
    hash.u64(value.minimums.len().try_into().expect("minimum count"));
    for minimum in &value.minimums {
        hash_rules_source(hash, &minimum.source);
        hash.i64(minimum.minimum.get());
    }
    hash.u64(
        value
            .chosen_variables
            .len()
            .try_into()
            .expect("chosen variable count"),
    );
    for (variable, number) in &value.chosen_variables {
        hash.u32(variable.0);
        hash.i64(number.get());
    }
    hash.u64(
        value
            .calculation_order
            .len()
            .try_into()
            .expect("cost order count"),
    );
    for stage in &value.calculation_order {
        hash.tag(match stage {
            CostStage::Alternative => 1,
            CostStage::Additional => 2,
            CostStage::Increase => 3,
            CostStage::Reduction => 4,
            CostStage::Minimum => 5,
        });
    }
}

pub(in crate::state) fn hash_cost_components<H: StateHasher>(
    hash: &mut H,
    values: &[CostComponent],
) {
    hash.u64(values.len().try_into().expect("cost component count"));
    for component in values {
        hash.u32(component.id.0);
        match component.kind {
            CostComponentKind::Mana(requirement) => {
                hash.tag(1);
                hash_mana_requirement(hash, requirement);
            }
            CostComponentKind::NonMana(rule) => {
                hash.tag(2);
                hash.u32(rule.0);
            }
        }
        match &component.source {
            Some(source) => {
                hash.tag(1);
                hash_rules_source(hash, source);
            }
            None => hash.tag(0),
        }
    }
}

pub(in crate::state) fn hash_mana_requirement<H: StateHasher>(
    hash: &mut H,
    value: ManaRequirement,
) {
    match value {
        ManaRequirement::Generic(amount) => {
            hash.tag(1);
            hash.i64(amount.get());
        }
        ManaRequirement::Colored(color, amount) => {
            hash.tag(2);
            hash_color(hash, color);
            hash.i64(amount.get());
        }
        ManaRequirement::Hybrid(first, second, amount) => {
            hash.tag(5);
            hash_color(hash, first);
            hash_color(hash, second);
            hash.i64(amount.get());
        }
        ManaRequirement::Colorless(amount) => {
            hash.tag(3);
            hash.i64(amount.get());
        }
        ManaRequirement::Snow(amount) => {
            hash.tag(4);
            hash.i64(amount.get());
        }
    }
}

pub(in crate::state) fn hash_cost_adjustments<H: StateHasher>(
    hash: &mut H,
    values: &[super::super::CostAdjustment],
) {
    hash.u64(values.len().try_into().expect("cost adjustment count"));
    for adjustment in values {
        hash_rules_source(hash, &adjustment.source);
        hash.i64(adjustment.amount.get());
    }
}

/// The payments made are a multiset: which source paid what, in no order.
pub(in crate::state) fn hash_payment<H: StateHasher>(hash: &mut H, value: &PaymentRecord) {
    hash.u64(value.payments.len().try_into().expect("payment count"));
    hash.begin_set();
    for payment in &value.payments {
        hash.u32(payment.requirement.0);
        hash_rules_source(hash, &payment.source);
        hash.event(payment.produced_by);
        hash.i64(payment.amount.get());
        hash.u64(
            payment
                .riders
                .len()
                .try_into()
                .expect("payment rider count"),
        );
        for rider in &payment.riders {
            hash.u32(rider.0);
        }
        hash_mana_kind(hash, payment.kind);
        hash.bool(payment.snow);
        hash.u64(
            payment
                .restrictions
                .len()
                .try_into()
                .expect("payment restriction count"),
        );
        for restriction in &payment.restrictions {
            hash.u32(restriction.0);
        }
        hash.next_item();
    }
    hash.end_set();
}
