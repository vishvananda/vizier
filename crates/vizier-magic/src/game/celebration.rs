//! Capture event-time entry control and card types before later changes erase them.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    GameInstanceId, HistoryObservation, HistoryObservationKind, MagicState, ObjectRole,
    ZoneChangeBatch, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn entry_fact(
    query: RulesQuery<'_>,
    object: ObjectId,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let Some(current) = query.object(object) else {
        return Ok(());
    };
    if !matches!(current.role, ObjectRole::Permanent(_))
        || current.location != query.location(ZoneKind::Battlefield, None)
    {
        return Ok(());
    }
    let characteristics = query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if query
        .pack
        .land_type()
        .is_some_and(|land| characteristics.type_line.card_types.contains(&land))
    {
        return Ok(());
    }
    let Some(controller) = characteristics.controller else {
        return Ok(());
    };
    facts
        .entry(current.game)
        .or_default()
        .push(HistoryObservation {
            flow: query.address().flow,
            turn: query.active_flow().turn.turn,
            kind: HistoryObservationKind::NonlandPermanentEntered { controller },
        });
    Ok(())
}

pub(super) fn zone_entries(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(changes.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    for transition in &changes.transitions {
        if transition.from.location == query.location(ZoneKind::Battlefield, None) {
            continue;
        }
        for successor in &transition.successors {
            entry_fact(query, successor.object.id, facts)?;
        }
    }
    Ok(())
}

pub(super) fn created_entry(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    object: &crate::state::ObjectState,
    facts: &mut BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<(), EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(object.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    entry_fact(query, object.id, facts)
}

/// Whether this exact live battlefield incarnation entered in the current
/// flow's turn. Control changes do not alter its battlefield-entry timestamp.
pub(in crate::game) fn entered_this_turn(query: RulesQuery<'_>, object: ObjectId) -> Option<bool> {
    let object = query.object(object)?;
    if object.location != query.location(ZoneKind::Battlefield, None) {
        return None;
    }
    let ObjectRole::Permanent(permanent) = &object.role else {
        return None;
    };
    Some(permanent.battlefield_timestamp >= query.active_flow().turn.started_at)
}

#[cfg(test)]
#[path = "celebration_tests.rs"]
pub(crate) mod tests;
