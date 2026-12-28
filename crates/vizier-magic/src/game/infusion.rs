//! Infusion reads actual gains, not the current life total or net life change.
use super::query::RulesQuery;
use crate::state::HistoryFactKind;
use vizier_core::PlayerId;

pub(super) fn active(query: RulesQuery<'_>, player: PlayerId) -> Option<bool> {
    query.player(player)?;
    Some(super::turn_history::this_turn(query).any(
        |fact| matches!(fact, HistoryFactKind::LifeGained { player: gained, .. } if *gained == player),
    ))
}

/// The separate gains of this turn, one fact for each (rule 119.9), in one
/// pass over the facts of the turn.
pub(super) fn events(query: RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    query.player(player)?;
    let gains = super::turn_history::this_turn(query).filter(
        |fact| matches!(fact, HistoryFactKind::LifeGained { player: gained, .. } if *gained == player),
    );
    i64::try_from(gains.count()).ok()
}

/// Sum actual gains in one pass. Life loss does not reduce the total.
pub(super) fn amount(query: RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    query.player(player)?;
    sum_gains(super::turn_history::this_turn(query), player)
}

fn sum_gains<'a>(
    mut facts: impl Iterator<Item = &'a HistoryFactKind>,
    player: PlayerId,
) -> Option<i64> {
    facts.try_fold(0_i64, |total, fact| {
        if let HistoryFactKind::LifeGained {
            player: gained,
            amount,
        } = fact
            && *gained == player
        {
            total.checked_add(amount.get())
        } else {
            Some(total)
        }
    })
}

#[cfg(test)]
#[path = "infusion_tests.rs"]
pub(crate) mod tests;
