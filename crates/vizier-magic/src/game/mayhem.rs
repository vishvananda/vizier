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
        || cost_of(engine, object).is_none()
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

/// The cost of a mayhem cast. A mayhem cost that is the mana cost is the one
/// of the face that the cast is for: a half of a split card (rule 709.3a) or
/// an Adventure (rule 715.3a).
pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    can_play(engine, object, player).then_some(())?;
    let cost = cost_of(engine, object)?;
    let main = engine.pack.default_face(engine.card_definition(object)?)?;
    if cost != main.mana_cost {
        return Some(cost);
    }
    let announced = engine.selected_spell_face(object)?;
    let cost = engine.pack.catalog().face(announced)?.mana_cost;
    // A face with no mana cost has none to pay (rule 118.6).
    (!engine.pack.catalog().cost(cost)?.symbols.is_empty()).then_some(cost)
}

fn cost_of(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::mayhem(&engine.pack, face, held.as_deref())
}

pub(super) fn discard_observations(
    state: &crate::state::MagicState,
    changes: &crate::state::ZoneChangeBatch,
    facts: &mut super::turn_history::GameObservations,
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
                facts.push(
                    changes.game,
                    HistoryObservation {
                        flow,
                        turn: active.turn.turn,
                        kind: HistoryObservationKind::CardDiscarded {
                            player,
                            card: ObjectReference::Live(successor.object.id),
                        },
                    },
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "mayhem_tests.rs"]
pub(crate) mod tests;
