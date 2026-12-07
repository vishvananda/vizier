use super::CastingMana;
use crate::state::{
    CostComponentId, GameInt, ManaKind, Payment, PaymentRecord, RuleTag, RulesSource,
};
use vizier_core::EventSeq;

pub(in crate::game) fn total_payment_includes_colorless_preserves_colored_thresholds() {
    let payment = PaymentRecord {
        payments: [
            (ManaKind::Blue, 1),
            (ManaKind::Blue, 2),
            (ManaKind::White, 2),
            (ManaKind::Colorless, 8),
            (ManaKind::Green, 0),
        ]
        .into_iter()
        .map(|(kind, amount)| Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Rule(RuleTag(0)),
            produced_by: EventSeq(0),
            amount: GameInt::from(amount),
            riders: Vec::new(),
            kind,
            snow: false,
            restrictions: Vec::new(),
        })
        .collect(),
    };
    let spent = CastingMana::from_payment(&payment);
    assert_eq!(spent.total(), 13);
    assert_eq!(spent.spent(None), 3);
    assert_eq!(spent.spent(Some(vizier_content_magic::ManaColor::Blue)), 3);
    assert_eq!(spent.colors(), 2);
    assert_eq!(CastingMana::default().total(), 0);
}
