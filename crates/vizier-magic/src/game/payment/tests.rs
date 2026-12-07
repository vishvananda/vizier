use vizier_core::{EventSeq, ObjectId};

use super::ManaAbilityActivation;
use crate::state::{
    CostComponentId, ManaKind, ManaRiderId, ObjectReference, Payment, PaymentRecord, RulesSource,
};

fn activation(index: u32) -> ManaAbilityActivation {
    ManaAbilityActivation {
        source: ObjectId::from_parts(0, index),
        ability_ordinal: index,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    }
}

fn record(riders: Vec<ManaRiderId>) -> PaymentRecord {
    PaymentRecord {
        payments: vec![Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Object(ObjectReference::Live(ObjectId::from_parts(0, 1))),
            produced_by: EventSeq(1),
            amount: 1_i64.into(),
            riders,
            kind: ManaKind::Colorless,
            snow: false,
            restrictions: Vec::new(),
        }],
    }
}

#[test]
fn automatic_payment_rejects_different_rider_consequences() {
    let plans = vec![
        (vec![activation(1)], record(Vec::new())),
        (vec![activation(2)], record(vec![ManaRiderId(1)])),
    ];

    assert_eq!(super::super::payment_search::unique_rider_plan(plans), None);
}
