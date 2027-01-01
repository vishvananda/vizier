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
    CounterKindId, EXCESS_DAMAGE_LIMIT, Happening, HistoryFactKind, HistoryObservation,
    HistoryObservationKind, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    ZoneChangeBatch, ZoneKind, ZoneMoveReason,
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
            let by = Happening::TargetedBy(observed.controller);
            for happening in [Happening::Targeted, by] {
                record(state, pack, rules, (stack.game, target, happening), facts)?;
            }
        }
    }
    counters(state, pack, rules, event, facts)?;
    // Rule 603.2: the tap ordinals read the permanents that became tapped.
    if pack.watches_tap_ordinals()
        && let MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            ..
        } = event
        && !before.tapped
        && after.tapped
        && let Some(tapped) = state.objects().get(*object)
    {
        let happening = (tapped.game, *object, Happening::Tapped);
        record(state, pack, rules, happening, facts)?;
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
        arrivals(state, pack, rules, changes, facts)?;
    }
    Ok(())
}

/// How each card of the change came into a graveyard. A card that a mill moves
/// keeps the record in exile also (rule 701.17c). A hidden zone takes no record
/// (rule 400.2), and the card that leaves takes none with it (rule 400.7). A
/// discard is kept only for a pack that asks.
fn arrivals(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let asked = pack.watches_arrival_causes();
    let mut moved = changes
        .transitions
        .iter()
        .filter_map(|transition| {
            let happening = match transition.reason {
                ZoneMoveReason::Mill => Happening::Milled,
                // Rule 702.35a: a discarded card with madness that its owner
                // does not cast was discarded where it arrives.
                ZoneMoveReason::Discard(_) | ZoneMoveReason::DeclinedMadness if asked => {
                    Happening::Discarded
                }
                ZoneMoveReason::Ordinary
                | ZoneMoveReason::Discard(_)
                | ZoneMoveReason::RetainedDraw
                | ZoneMoveReason::DeclinedMadness
                | ZoneMoveReason::Sacrifice
                | ZoneMoveReason::Exploit(_) => return None,
            };
            Some((happening, &transition.successors))
        })
        .flat_map(|(happening, successors)| {
            successors
                .iter()
                .map(move |successor| (happening, successor))
        })
        .peekable();
    if moved.peek().is_none() {
        return Ok(());
    }
    let Some(context) = state.active_or_enclosing_flow(changes.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    for (happening, successor) in moved {
        let kind = query
            .active_game()
            .regions
            .get(successor.to.location.region)
            .map(|region| region.kind);
        let public = kind == Some(ZoneKind::Graveyard)
            || kind == Some(ZoneKind::Exile) && happening == Happening::Milled;
        if public && query.object(successor.object.id).is_some() {
            facts.push(
                changes.game,
                HistoryObservation {
                    flow: context.address().flow,
                    turn: context.flow().turn.turn,
                    kind: HistoryObservationKind::Happened {
                        object: ObjectReference::Live(successor.object.id),
                        happening,
                    },
                },
            );
        }
    }
    Ok(())
}

/// The excess damage that each permanent of one damage event was dealt, for a
/// pack that asks for the amount (rule 120.10).
pub(super) fn excess_damage(
    state: &MagicState,
    excess: &super::turn_history::Excess,
    facts: &mut GameObservations,
) {
    for (object, amount) in excess {
        let Ok(amount) = u32::try_from(*amount) else {
            continue;
        };
        let Some(damaged) = state.objects().get(*object).filter(|_| amount > 0) else {
            continue;
        };
        let Some(context) = state.active_or_enclosing_flow(damaged.game) else {
            continue;
        };
        facts.push(
            damaged.game,
            HistoryObservation {
                flow: context.address().flow,
                turn: context.flow().turn.turn,
                kind: HistoryObservationKind::Happened {
                    object: ObjectReference::Live(*object),
                    happening: Happening::ExcessDamaged(amount.min(EXCESS_DAMAGE_LIMIT)),
                },
            },
        );
    }
}

/// The counters that the event puts on permanents, and for a pack that asks
/// who put them one more fact with that player. Work: one classification of
/// the event and, for damage, one query.
fn counters(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let actors = pack.watches_counter_actors();
    // Damage names no player: the controller of its source puts the counters.
    let query = if actors && matches!(event, MagicEventKind::DamageDealt(_)) {
        let address = state.active_flow_address();
        let query = RulesQuery::for_flow(state, address, pack, rules);
        Some(query.map_err(|_| EngineFault::ZoneTriggerRegion)?)
    } else {
        None
    };
    for placement in super::counter_placement_triggers::placements(query, event) {
        if placement.removed {
            continue;
        }
        let Some(object) = state.objects().get(placement.object) else {
            continue;
        };
        let put = |happening| (object.game, placement.object, happening);
        record(
            state,
            pack,
            rules,
            put(Happening::CountersPut(placement.kind)),
            facts,
        )?;
        if !actors {
            continue;
        }
        // Rule 122.6a: the controller puts the counters that an object
        // enters with.
        let player = match placement.by {
            Some(player) => Some(player),
            None => entering_controller(state, pack, rules, (object.game, placement.object))?,
        };
        if let Some(player) = player {
            let kind = placement.kind;
            record(
                state,
                pack,
                rules,
                put(Happening::CountersPutBy { player, kind }),
                facts,
            )?;
        }
    }
    Ok(())
}

fn entering_controller(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    (game, object): (crate::state::GameInstanceId, ObjectId),
) -> Result<Option<vizier_core::PlayerId>, EngineFault> {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(None);
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    Ok(query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::Characteristics)?
        .controller)
}

/// Whether such counters were put on the object in this turn, of one kind or
/// of any, by one player or by anyone.
pub(super) fn counters_put(
    query: RulesQuery<'_>,
    object: ObjectId,
    by: Option<vizier_core::PlayerId>,
    kind: Option<CounterKindId>,
) -> bool {
    let asked = |known: CounterKindId| kind.is_none_or(|kind| kind == known);
    happened(query, object, |known| match known {
        Happening::CountersPut(known) => by.is_none() && asked(known),
        Happening::CountersPutBy {
            player,
            kind: known,
        } => by == Some(player) && asked(known),
        Happening::Targeted
        | Happening::Tapped
        | Happening::TurnedFaceUp
        | Happening::Milled
        | Happening::RetainedDraw
        | Happening::Discarded
        | Happening::NoncombatDamaged
        | Happening::AttackedPlayer(_)
        | Happening::ExcessDamaged(_)
        | Happening::TargetedBy(_) => false,
    })
}

/// Only an actual change of status on a permanent counts (rule 708.8).
/// Use the same test when locating the primitive for a history marker.
pub(super) fn turns_face_up(
    before: &crate::state::FaceState,
    after: &crate::state::FaceState,
) -> bool {
    before.face_down.is_some() && after.face_down.is_none()
}

pub(super) fn turned_face_up(state: &MagicState, object: ObjectId, facts: &mut GameObservations) {
    let Some(permanent) = state.objects().get(object) else {
        return;
    };
    if !matches!(&permanent.role, ObjectRole::Permanent(role) if !role.phased_out) {
        return;
    }
    let Some(context) = state.active_or_enclosing_flow(permanent.game) else {
        return;
    };
    // The history reducer deduplicates these observations, including replay.
    facts.push(
        permanent.game,
        observation(context, object, Happening::TurnedFaceUp),
    );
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
    facts.push(game, observation(context, object, happening));
    Ok(())
}

fn observation(
    context: crate::state::FlowContext<'_>,
    object: ObjectId,
    happening: Happening,
) -> HistoryObservation {
    HistoryObservation {
        flow: context.address().flow,
        turn: context.flow().turn.turn,
        kind: HistoryObservationKind::Happened {
            object: ObjectReference::Live(object),
            happening,
        },
    }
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
