//! Include life paid by special mana sources in a printed life cost's admission.
use super::{MagicEngine, PlayerId, StackChoices, evaluate_number};
use vizier_content_magic::{NumberExpr, NumberQuery};

/// The amount of a printed life cost. A count of the game is read as the cost
/// is determined and paid (rule 601.2f): the other cards of the payer's hand
/// the counters on the source, and the payer's commander color identity.
pub(super) fn amount(
    engine: &MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    count: &NumberExpr,
    choices: &StackChoices,
) -> Option<u64> {
    if let NumberExpr::Extension(NumberQuery::ControllerHandCardCount) = count {
        let hand = engine.location(crate::state::ZoneKind::Hand, Some(player));
        let cards = engine.objects_in(hand).iter();
        u64::try_from(cards.filter(|card| **card != subject.object()).count()).ok()
    } else if let NumberExpr::Extension(NumberQuery::ControllerCommanderColorCount) = count {
        use crate::state::ManaKind;
        let colors = vec![
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ];
        u64::try_from(
            crate::game::mana_colors_among::in_identity(engine.rules_query(), player, colors).len(),
        )
        .ok()
    } else if let NumberExpr::Extension(NumberQuery::SourceCounterCount(counter)) = count {
        let source = super::additional_cost_source_object(subject)?;
        let kind = crate::game::source_counter::kind_id(*counter);
        let counters = &engine.state.active_object(source)?.counters;
        u64::try_from(counters.get(&kind).map_or(0, |count| count.get())).ok()
    } else if let NumberExpr::Add(left, right) = count {
        amount(engine, player, subject, left, choices)?
            .checked_add(amount(engine, player, subject, right, choices)?)
    } else {
        u64::try_from(evaluate_number(count, choices)?).ok()
    }
}
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    count: &vizier_content_magic::NumberExpr,
    choices: &StackChoices,
) -> bool {
    let Some(amount) = amount(engine, player, subject, count, choices) else {
        return false;
    };
    // Any player can pay 0 life (rule 119.4b).
    if amount == 0 {
        return true;
    }
    let selected = engine.in_flight.as_ref().map_or(&[][..], |in_flight| {
        in_flight.activated_special_mana.as_slice()
    });
    crate::game::life_paid_mana::selected_payment_cost(engine, player, selected)
        .and_then(|selected| selected.checked_add(amount))
        .is_some_and(|total| engine.can_pay_subject_life(player, total, subject))
}
