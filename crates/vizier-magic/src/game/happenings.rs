//! What happened to one object this turn, for an ability that triggers the
//! first time each turn (rule 603.2). The record is a fact of the turn
//! history, kept once however often, and only for a pack that asks. A card
//! that a mill moved to a public zone keeps a fact too (rule 701.17c).
//!
//! Work for each committed event: one classification of the event, then one
//! scan of the facts for each object it names.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::EngineFault;
use super::query::RulesQuery;
use super::turn_history::GameObservations;
use crate::state::{
    CounterKindId, Happening, HistoryFactKind, HistoryObservation, HistoryObservationKind,
    MagicEventKind, MagicState, ObjectReference, ObjectRole, ZoneChangeBatch, ZoneKind,
    ZoneMoveReason,
};

pub(super) fn observe(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    if !pack.watches_object_happenings() {
        return Ok(());
    }
    for observed in super::ward_triggers::observations(state, event) {
        let Some(stack) = state.objects().get(observed.stack) else {
            continue;
        };
        for target in observed.targets {
            record(
                state,
                pack,
                rules,
                (stack.game, target, Happening::Targeted),
                facts,
            )?;
        }
    }
    for placement in super::counter_placement_triggers::placements(None, event) {
        if placement.removed {
            continue;
        }
        let Some(object) = state.objects().get(placement.object) else {
            continue;
        };
        record(
            state,
            pack,
            rules,
            (
                object.game,
                placement.object,
                Happening::CountersPut(placement.kind),
            ),
            facts,
        )?;
    }
    for (game, attacker, player) in super::attack_ban::declared_players(event) {
        record(
            state,
            pack,
            rules,
            (game, attacker, Happening::AttackedPlayer(player)),
            facts,
        )?;
    }
    if let MagicEventKind::ZoneChanged(changes) = event {
        milled(state, pack, rules, changes, facts)?;
    }
    Ok(())
}

/// The cards that a mill put into a graveyard, or into exile when a
/// replacement sent them there. A hidden zone takes no record.
fn milled(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let mut arrivals = changes
        .transitions
        .iter()
        .filter(|transition| transition.reason == ZoneMoveReason::Mill)
        .flat_map(|transition| &transition.successors)
        .peekable();
    if arrivals.peek().is_none() {
        return Ok(());
    }
    let Some(context) = state.active_or_enclosing_flow(changes.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    for successor in arrivals {
        let public = query
            .active_game()
            .regions
            .get(successor.to.location.region)
            .is_some_and(|region| matches!(region.kind, ZoneKind::Graveyard | ZoneKind::Exile));
        if public && query.object(successor.object.id).is_some() {
            facts.push(
                changes.game,
                HistoryObservation {
                    flow: context.address().flow,
                    turn: context.flow().turn.turn,
                    kind: HistoryObservationKind::Happened {
                        object: ObjectReference::Live(successor.object.id),
                        happening: Happening::Milled,
                    },
                },
            );
        }
    }
    Ok(())
}

/// Record one happening of a permanent that has no such fact yet.
fn record(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (game, object, happening): (crate::state::GameInstanceId, ObjectId, Happening),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let permanent = query.object(object).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    );
    if !permanent || happened(query, object, |known| known == happening) {
        return Ok(());
    }
    facts.push(
        game,
        HistoryObservation {
            flow: context.address().flow,
            turn: context.flow().turn.turn,
            kind: HistoryObservationKind::Happened {
                object: ObjectReference::Live(object),
                happening,
            },
        },
    );
    Ok(())
}

/// Whether the turn history holds such a happening of this object. An
/// observer reads it before the event that it observes is recorded.
pub(super) fn happened(
    query: RulesQuery<'_>,
    object: ObjectId,
    mut matches: impl FnMut(Happening) -> bool,
) -> bool {
    query.active_game().rules_history.facts.iter().any(|fact| {
        fact.flow == query.address().flow
            && fact.turn == query.active_flow().turn.turn
            && matches!(&fact.kind, HistoryFactKind::Happened { object: known, happening }
                if *known == ObjectReference::Live(object) && matches(*happening))
    })
}

/// Whether counters of the watched kind, or of any kind, were put on the
/// object before this turn's event.
pub(super) fn had_counters(
    query: RulesQuery<'_>,
    object: ObjectId,
    kind: Option<CounterKindId>,
) -> bool {
    happened(query, object, |known| {
        if let Happening::CountersPut(known) = known {
            kind.is_none_or(|kind| kind == known)
        } else {
            false
        }
    })
}
