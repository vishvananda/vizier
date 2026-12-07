//! Void's Magic-specific turn predicate, recorded from primitive events.
use std::collections::BTreeMap;

use super::{EngineFault, query::RulesQuery};
use crate::state::{
    CharacteristicRules, GameInstanceId, HistoryFactKind, HistoryObservation,
    HistoryObservationKind, MagicEventKind, MagicState, ObjectRole, WarpCost, ZoneKind,
};

pub(super) fn condition(query: RulesQuery<'_>) -> bool {
    super::turn_history::this_turn(query).any(|kind| {
        matches!(
            kind,
            HistoryFactKind::NonlandPermanentLeft | HistoryFactKind::SpellWarped
        )
    })
}

pub(super) fn observe(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let MagicEventKind::ZoneChanged(batch) = event else {
        return Ok(());
    };
    let Some(context) = state.active_or_enclosing_flow(batch.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let stack = query.location(ZoneKind::Stack, None);
    let land = pack.land_type();
    for transition in &batch.transitions {
        // Use event-time types. A land creature is still a land; tokens count,
        // phasing does not change zones, and no destination is privileged.
        let nonland_left = transition.from.location == battlefield
            && !land.is_some_and(|land| {
                transition
                    .last_known
                    .characteristics
                    .type_line
                    .card_types
                    .contains(&land)
            });
        let warped = transition.successors.iter().any(|successor| {
            successor.to.location == stack
                && matches!(&successor.object.role, ObjectRole::Spell(spell)
                    if spell.choices.warped == WarpCost::Paid)
        });
        for kind in [
            nonland_left.then_some(HistoryObservationKind::NonlandPermanentLeft),
            warped.then_some(HistoryObservationKind::SpellWarped),
        ]
        .into_iter()
        .flatten()
        {
            facts
                .entry(batch.game)
                .or_default()
                .push(HistoryObservation {
                    flow: context.address().flow,
                    turn: context.flow().turn.turn,
                    kind,
                });
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "void_history_tests.rs"]
pub(super) mod tests;
