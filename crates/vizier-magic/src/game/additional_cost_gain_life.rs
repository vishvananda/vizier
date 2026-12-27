//! Admission and planning for a recipient life gain payment use the shared life owner.
use super::{MagicEngine, PlayerId};
use crate::state::MagicEventKind;
use vizier_content_magic::{NumberExpr, TargetPredicate};

pub(super) fn plan<'a>(
    engine: &MagicEngine,
    payer: PlayerId,
    recipient: &TargetPredicate,
    amount: &NumberExpr,
    chosen: Option<PlayerId>,
    preceding: impl DoubleEndedIterator<Item = &'a MagicEventKind> + Clone,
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
    // The first opponent who can gain the life stands for the payment until
    // the payer has chosen one (rule 601.2h).
    let opponent = match chosen {
        Some(opponent) => recipients(engine, payer, *amount)
            .contains(&opponent)
            .then_some(opponent)?,
        None => recipients(engine, payer, *amount).first().copied()?,
    };
    crate::game::trigger_life::change_after(engine.rules_query(), preceding, opponent, *amount)
        .ok()?
}

/// The opponents of `payer` who can gain `amount` life (rules 118.3 and
/// 119.7).
pub(in crate::game) fn recipients(
    engine: &MagicEngine,
    payer: PlayerId,
    amount: i64,
) -> Vec<PlayerId> {
    crate::game::entry_values::opponents(engine, payer)
        .into_iter()
        .filter(|opponent| {
            crate::game::trigger_life::change_after(
                engine.rules_query(),
                std::iter::empty(),
                *opponent,
                amount,
            )
            .is_ok_and(|change| change.is_some())
        })
        .collect()
}

/// Keep ordered life planning beside its admission hook.
pub(super) fn append(
    engine: &MagicEngine,
    payer: PlayerId,
    cost: &vizier_content_magic::AdditionalCostDefinition,
    chosen: Option<PlayerId>,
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
        chosen,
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
