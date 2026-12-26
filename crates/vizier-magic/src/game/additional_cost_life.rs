//! Include life paid by special mana sources in a printed life cost's admission.
use super::{MagicEngine, PlayerId, StackChoices, evaluate_number};
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    count: &vizier_content_magic::NumberExpr,
    choices: &StackChoices,
) -> bool {
    let Some(amount) =
        evaluate_number(count, choices).and_then(|amount| u64::try_from(amount).ok())
    else {
        return false;
    };
    let selected = engine.in_flight.as_ref().map_or(&[][..], |in_flight| {
        in_flight.activated_special_mana.as_slice()
    });
    crate::game::life_paid_mana::selected_payment_cost(engine, player, selected)
        .and_then(|selected| selected.checked_add(amount))
        .is_some_and(|total| engine.can_pay_subject_life(player, total, subject))
}
