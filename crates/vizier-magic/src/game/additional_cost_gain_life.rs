//! Admission and planning for a recipient life gain payment use the shared life owner.
use super::{MagicEngine, PlayerId};
use crate::state::MagicEventKind;
use vizier_content_magic::{NumberExpr, TargetPredicate};

pub(super) fn plan<'a>(
    engine: &MagicEngine,
    payer: PlayerId,
    recipient: &TargetPredicate,
    amount: &NumberExpr,
    preceding: impl DoubleEndedIterator<Item = &'a MagicEventKind>,
) -> Option<MagicEventKind> {
    if *recipient != TargetPredicate::OpponentPlayer {
        return None;
    }
    let NumberExpr::Constant(amount) = amount else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let opponents = crate::game::entry_values::opponents(engine, payer);
    let [opponent] = opponents.as_slice() else {
        return None;
    };
    crate::game::trigger_life::change_after(engine.rules_query(), preceding, *opponent, *amount)
        .ok()?
}

/// Keep ordered life planning beside its admission hook.
pub(super) fn append(
    engine: &MagicEngine,
    payer: PlayerId,
    cost: &vizier_content_magic::AdditionalCostDefinition,
    preceding: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let vizier_content_magic::AdditionalCostDefinition::GainLife { recipient, amount } = cost
    else {
        return None;
    };
    let event = plan(
        engine,
        payer,
        recipient,
        amount,
        preceding.iter().chain(mutations.iter()),
    )?;
    mutations.push(event);
    Some(())
}

/// Each other player gains the life (rules 118.3 and 119.7): where one of them
/// cannot gain it, the cost cannot be paid. One event for each other player.
pub(super) fn others<'a>(
    engine: &MagicEngine,
    payer: PlayerId,
    amount: u16,
    preceding: &(impl DoubleEndedIterator<Item = &'a MagicEventKind> + Clone),
) -> Option<Vec<MagicEventKind>> {
    // The players differ, so no event of this list changes another's total.
    engine
        .participating_players()
        .into_iter()
        .filter(|player| *player != payer)
        .map(|player| {
            crate::game::trigger_life::change_after(
                engine.rules_query(),
                preceding.clone(),
                player,
                i64::from(amount),
            )
            .ok()?
        })
        .collect()
}
