//! Mayhem permission (CR 702.187); ordinary casting/land timing still applies.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{HistoryFactKind, ObjectReference, RuleTag, ZoneKind};
use vizier_content_magic::CostExprId;

pub(super) const MAYHEM_CAST: RuleTag = RuleTag(70_187);

pub(super) fn can_play(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let Some(current) = engine.state.active_object(object) else {
        return false;
    };
    if current.location != engine.location(ZoneKind::Graveyard, Some(player))
        || engine.owner(object) != Some(player)
        || engine
            .card_definition(object)
            .and_then(|id| engine.pack.default_face(id))
            .is_none_or(|face| face.mayhem.is_none())
    {
        return false;
    }
    engine
        .rules_query()
        .active_game()
        .rules_history
        .facts
        .iter()
        .any(|fact| {
            fact.flow == engine.active_flow_id()
                && fact.turn == engine.active_flow().turn.turn
                && matches!(&fact.kind, HistoryFactKind::Discarded { player: discarder, card }
                if *discarder == player && *card == ObjectReference::Live(object))
        })
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    can_play(engine, object, player).then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    Some(face.mayhem.as_ref()?.cost.unwrap_or(face.mana_cost))
}

pub(super) fn discard_observations(
    state: &crate::state::MagicState,
    changes: &crate::state::ZoneChangeBatch,
    facts: &mut std::collections::BTreeMap<
        crate::state::GameInstanceId,
        Vec<crate::state::HistoryObservation>,
    >,
) {
    use crate::state::{HistoryObservation, HistoryObservationKind, ZoneMoveReason};
    let Some(context) = state.active_or_enclosing_flow(changes.game) else {
        return;
    };
    let flow = context.address().flow;
    let active = context.flow();
    for transition in &changes.transitions {
        if !matches!(transition.reason, ZoneMoveReason::Discard(_)) {
            continue;
        }
        let player = transition.last_known.effective_owner;
        for successor in &transition.successors {
            if successor.object.game == changes.game
                && Some(successor.to.location)
                    == context.location(ZoneKind::Graveyard, Some(player))
            {
                facts
                    .entry(changes.game)
                    .or_default()
                    .push(HistoryObservation {
                        flow,
                        turn: active.turn.turn,
                        kind: HistoryObservationKind::CardDiscarded {
                            player,
                            card: ObjectReference::Live(successor.object.id),
                        },
                    });
            }
        }
    }
}

#[cfg(test)]
#[path = "mayhem_tests.rs"]
pub(crate) mod tests;
