//! Finish cost substitutions before committing a spell's payment transaction.
use super::{convoke, delve, improvise, waterbend};
use crate::game::mana::ManaPayment;
use vizier_core::EventSeq;

pub(in crate::game) fn finalize(payment: &mut ManaPayment, event: EventSeq) -> bool {
    if !improvise::finalize_payment(payment) || !delve::finalize_payment(payment, event) {
        return false;
    }
    payment
        .remaining
        .retain(|unit| !convoke::is_convoke_unit(unit));
    convoke::finalize_payment(&mut payment.record);
    waterbend::finalize(payment, event);
    true
}
