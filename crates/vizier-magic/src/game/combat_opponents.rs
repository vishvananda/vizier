//! Record one public fact per blocker and attacker (509.1g–h).
//! The blocker's controller at the event holds both references. They
//! remap to last-known information independently when a combatant leaves.
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CombatState, DesignationKindId, DesignationOccurrenceId, DesignationState, Duration,
    MagicEventKind, ObjectReference, ObjectRole, RulesSource, TurnIdRef, TypedValue, ZoneKind,
};
use std::collections::BTreeSet;
use vizier_core::ObjectId;

pub(super) const MARKER: DesignationKindId = DesignationKindId(34);

pub(super) fn record(
    engine: &MagicEngine,
    combat: &CombatState,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let game = engine.state.active_game_id();
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game,
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
    });
    let mut events = Vec::new();
    for (&player, state) in &engine.active_game().players {
        let mut pairs = combat
            .blockers
            .iter()
            .filter(|block| block.controller == player)
            .flat_map(|block| {
                block
                    .attackers
                    .iter()
                    .map(|&attacker| (block.blocker, attacker))
            })
            .peekable();
        if pairs.peek().is_none() {
            continue;
        }
        // Only live pairs from this turn can be duplicates. All records,
        // including unrelated designations and snapshots, reserve their IDs.
        let mut seen = BTreeSet::new();
        let mut last = 0;
        for marker in &state.designations {
            last = last.max(marker.id.0);
            if marker.kind == MARKER
                && marker.duration == duration
                && let (
                    RulesSource::Object(ObjectReference::Live(blocker)),
                    TypedValue::Object(ObjectReference::Live(attacker)),
                ) = (&marker.source, &marker.value)
            {
                seen.insert((*blocker, *attacker));
            }
        }
        let mut after = None;
        for (blocker, attacker) in pairs {
            if !seen.insert((blocker, attacker)) {
                continue;
            }
            last = last.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
            after
                .get_or_insert_with(|| {
                    let mut records =
                        Vec::with_capacity(state.designations.len() + combat.blockers.len());
                    records.extend_from_slice(&state.designations);
                    records
                })
                .push(DesignationState {
                    id: DesignationOccurrenceId(last),
                    kind: MARKER,
                    slot: 0,
                    value: TypedValue::Object(ObjectReference::Live(attacker)),
                    source: RulesSource::Object(ObjectReference::Live(blocker)),
                    created_at: engine.state.next_timestamp,
                    duration: duration.clone(),
                });
        }
        if let Some(after) = after {
            events.push(MagicEventKind::PlayerDesignationsChanged {
                game,
                player,
                before: state.designations.clone(),
                after,
            });
        }
    }
    Ok(events)
}

pub(super) fn opponents(
    query: RulesQuery<'_>,
    subject: &ObjectReference,
) -> Option<BTreeSet<ObjectId>> {
    let mut opponents = BTreeSet::new();
    let creature = query
        .pack
        .permanent_type_id(vizier_content_magic::PermanentType::Creature)?;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for marker in query
        .active_game()
        .players
        .values()
        .flat_map(|player| &player.designations)
    {
        if marker.kind != MARKER || !query.duration_active(&marker.duration) {
            continue;
        }
        let (RulesSource::Object(blocker), TypedValue::Object(attacker)) =
            (&marker.source, &marker.value)
        else {
            return None;
        };
        let other = if blocker == subject {
            attacker
        } else if attacker == subject {
            blocker
        } else {
            continue;
        };
        if let ObjectReference::Live(object) = other && query.object(*object).is_some_and(|state| {
            state.location == battlefield
                && !matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        })
            && query
                .current_characteristics_shared(*object)
                .ok()?
                .type_line
                .card_types
                .contains(&creature)
        {
            opponents.insert(*object);
        }
    }
    Some(opponents)
}
