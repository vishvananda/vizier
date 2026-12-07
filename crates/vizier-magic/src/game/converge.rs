//! One actual-payment count for both resolving spells and entry replacements.
use super::query::RulesQuery;
use crate::state::{CastMethod, ObjectReference, ObjectRole, PaymentRecord};

pub(super) fn count(payment: &PaymentRecord) -> i64 {
    super::mana_spent::CastingMana::from_payment(payment).colors()
}

pub(super) fn source_count(query: RulesQuery<'_>, source: &ObjectReference) -> i64 {
    let ObjectReference::Live(source) = source else {
        return 0;
    };
    let Some(object) = query.object(*source) else {
        return 0;
    };
    match &object.role {
        ObjectRole::Spell(spell) if spell.cast_via != CastMethod::Copy => count(&spell.payment),
        _ => 0,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{CostComponentId, GameInt, ManaKind, Payment, RuleTag, RulesSource};
    use vizier_core::EventSeq;

    #[test]
    fn convoke_contributions_do_not_count_as_spent_mana_colors() {
        let mut payment = PaymentRecord {
            payments: vec![
                Payment {
                    requirement: CostComponentId(0),
                    source: RulesSource::Rule(RuleTag(0)),
                    produced_by: EventSeq(u64::MAX),
                    amount: 1.into(),
                    riders: Vec::new(),
                    kind: ManaKind::Green,
                    snow: false,
                    restrictions: Vec::new(),
                },
                Payment {
                    requirement: CostComponentId(1),
                    source: RulesSource::Rule(RuleTag(0)),
                    produced_by: EventSeq(1),
                    amount: 1.into(),
                    riders: Vec::new(),
                    kind: ManaKind::Blue,
                    snow: false,
                    restrictions: Vec::new(),
                },
            ],
        };
        super::super::payment::convoke::finalize_payment(&mut payment);
        assert_eq!(payment.payments.len(), 1);
        assert_eq!(count(&payment), 1);
        assert_eq!(payment.payments[0].kind, ManaKind::Blue);
    }

    pub(crate) fn actual_payment_counts_distinct_colors_and_ignores_colorless_and_zero() {
        super::super::resolution_evaluation::entry_draw_is_admitted_to_the_cursor_and_keeps_the_cast_predecessor();
        let payments = [
            (ManaKind::Green, 2),
            (ManaKind::Green, 1),
            (ManaKind::Blue, 1),
            (ManaKind::Colorless, 3),
            (ManaKind::Red, 0),
        ]
        .into_iter()
        .map(|(kind, amount)| Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Rule(RuleTag(0)),
            produced_by: EventSeq(0),
            amount: GameInt::from(amount),
            riders: Vec::new(),
            kind,
            snow: true,
            restrictions: Vec::new(),
        })
        .collect();
        assert_eq!(count(&PaymentRecord { payments }), 2);
        assert_eq!(
            count(&PaymentRecord {
                payments: Vec::new()
            }),
            0
        );
    }
}
