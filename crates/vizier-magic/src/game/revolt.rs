//! Departure control is a public turn fact (CR 207.2c), not ownership or a death.
use super::query::RulesQuery;
use crate::state::{
    HistoryFactKind, HistoryObservation, HistoryObservationKind, MagicState, ObjectRole,
    ZoneChangeBatch, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_core::PlayerId;

pub(super) fn departure_facts(
    state: &MagicState,
    changes: &ZoneChangeBatch,
    facts: &mut BTreeMap<crate::state::GameInstanceId, Vec<HistoryObservation>>,
) {
    let Some(context) = state.active_or_enclosing_flow(changes.game) else {
        return;
    };
    let flow = context.address().flow;
    let turn = context.flow().turn.turn;
    for transition in &changes.transitions {
        if state
            .instances
            .get(changes.game)
            .and_then(|game| game.regions.get(transition.from.location.region))
            .is_none_or(|region| region.kind != ZoneKind::Battlefield)
            || !matches!(transition.last_known.object.role, ObjectRole::Permanent(_))
        {
            continue;
        }
        let Some(controller) = transition.last_known.characteristics.controller else {
            continue;
        };
        facts
            .entry(changes.game)
            .or_default()
            .push(HistoryObservation {
                flow,
                turn,
                kind: HistoryObservationKind::PermanentLeft { controller },
            });
    }
}

pub(super) fn active(query: RulesQuery<'_>, player: PlayerId) -> Option<bool> {
    query.player(player)?;
    Some(super::turn_history::this_turn(query).any(|fact|
        matches!(fact, HistoryFactKind::PermanentLeft { controller } if *controller == player)))
}

#[cfg(test)]
#[path = "revolt_tests.rs"]
pub(crate) mod tests;
