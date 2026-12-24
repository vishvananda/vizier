//! The rules that keep a change from happening (rules 101.2 and 122.1):
//! counters that can't be put or removed, and permanents that can't become
//! untapped. A rule of an object is one of its own contributed restrictions,
//! and a rule of the players is a live rule found by its act, so no change
//! scans the permanents for the objects that it names.
//!
//! [`admit`] is the one gate of every staged event. A place that must know
//! before it acts, such as the payment of a cost, asks the same questions.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::CounterKind;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectChange, ProhibitedAct};

use super::EngineFault;
use super::object_change::stated;
use super::prohibition::{PlayerAct, player_prohibited};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use crate::state::{
    CauseRef, CounterKindId, DamageRecipient, MagicEventKind, MagicState, ObjectRole, ObjectState,
    RuleTag, RulesSource,
};

const ENTRY_COUNTER_RULE: RuleTag = RuleTag(122);

/// Whether counters of this kind can be put on the object.
pub(super) fn can_receive(query: RulesQuery<'_>, object: ObjectId, kind: CounterKindId) -> bool {
    !stated(query, object, |act| {
        matches!(act, ProhibitedAct::ReceiveCounters(named)
            if named.is_none_or(|named| super::source_counter::kind_id(named) == kind))
    })
}

/// Whether counters of this kind can be removed from the object.
pub(super) fn can_remove(query: RulesQuery<'_>, object: ObjectId, kind: CounterKindId) -> bool {
    !stated(query, object, |act| {
        matches!(act, ProhibitedAct::KeepsCounters(named)
            if super::source_counter::kind_id(*named) == kind)
    })
}

/// Whether the player can get counters of this kind.
pub(super) fn can_get(
    query: RulesQuery<'_>,
    player: PlayerId,
    kind: CounterKindId,
) -> Result<bool, EngineFault> {
    let act = if kind == super::source_counter::kind_id(CounterKind::Poison) {
        PlayerAct::GetPoisonCounters
    } else {
        PlayerAct::GetCounters
    };
    Ok(!player_prohibited(query, player, act)?)
}

/// Whether the permanent can be sacrificed.
pub(super) fn can_sacrifice(query: RulesQuery<'_>, object: ObjectId) -> bool {
    !super::object_change::prohibited(query, object, ObjectChange::Sacrifice)
}

/// Whether the permanent can become untapped.
pub(super) fn can_untap(query: RulesQuery<'_>, object: ObjectId) -> bool {
    !super::object_change::prohibited(query, object, ObjectChange::BecomeUntapped)
}

/// Whether the event happens. A part of it that a rule forbids is taken out
/// of it first, so no trigger or record sees that part.
///
/// A boundary can have no active game while a subgame is retired. Only an
/// event that a rule can forbid reads the active flow.
pub(super) fn admit(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &mut MagicEventKind,
) -> Result<bool, EngineFault> {
    if let MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before,
        after,
        ..
    } = event
    {
        return Ok(if after > before {
            can_receive(queries.query(state), *object, *kind)
        } else {
            after >= before || can_remove(queries.query(state), *object, *kind)
        });
    }
    if let MagicEventKind::PlayerCounterChanged {
        player,
        kind,
        before,
        after,
        ..
    } = event
    {
        return Ok(after <= before || can_get(queries.query(state), *player, *kind)?);
    }
    if let MagicEventKind::TeamCounterChanged {
        team,
        kind,
        before,
        after,
        ..
    } = event
    {
        let query = queries.query(state);
        let member = query
            .active_game()
            .teams
            .get(team)
            .and_then(|team| team.members.first().copied());
        return Ok(match member {
            Some(member) => after <= before || can_get(query, member, *kind)?,
            None => true,
        });
    }
    if let MagicEventKind::PermanentChanged {
        object,
        before,
        after,
        ..
    } = event
    {
        if before.tapped && !after.tapped && !can_untap(queries.query(state), *object) {
            after.tapped = true;
            return Ok(after != before);
        }
        return Ok(true);
    }
    if let MagicEventKind::DamageDealt(damage) = event {
        spare_recipients(queries.query(state), damage)?;
        return Ok(true);
    }
    strip_entry_counters(state, queries, event)?;
    Ok(true)
}

/// Infect and wither put counters as their damage is dealt (rule 120.3).
/// The damage keeps that result and its recipient gets no counter.
fn spare_recipients(
    query: RulesQuery<'_>,
    damage: &mut crate::state::DamageEvent,
) -> Result<(), EngineFault> {
    let minus = super::source_counter::kind_id(CounterKind::MinusOneMinusOne);
    let poison = super::source_counter::kind_id(CounterKind::Poison);
    for assignment in &mut damage.assignments {
        let Some(infect) = &mut assignment.infect else {
            continue;
        };
        for recipient in &assignment.recipients {
            match *recipient {
                DamageRecipient::Player { player, .. } => {
                    if !infect.creatures_only
                        && !infect.spared_players.contains(&player)
                        && !can_get(query, player, poison)?
                    {
                        infect.spared_players.push(player);
                    }
                }
                DamageRecipient::Object { object, .. } => {
                    if infect.creatures.contains(&object)
                        && !infect.spared_creatures.contains(&object)
                        && !can_receive(query, object, minus)
                    {
                        infect.spared_creatures.push(object);
                    }
                }
            }
        }
    }
    Ok(())
}

/// A permanent that can't have counters enters without them (rule 614.12).
/// The entry is previewed once, and only when it brings counters.
fn strip_entry_counters(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    let mut arriving: Vec<(ObjectId, CounterKindId)> = Vec::new();
    let mut note = |object: &ObjectState| {
        if matches!(object.role, ObjectRole::Permanent(_)) {
            arriving.extend(object.counters.keys().map(|kind| (object.id, *kind)));
        }
    };
    if let MagicEventKind::ZoneChanged(batch) = event {
        for transition in &batch.transitions {
            for successor in &transition.successors {
                note(&successor.object);
            }
        }
    } else if let MagicEventKind::ObjectCreated { object, .. } = event {
        note(object);
    }
    if arriving.is_empty() {
        return Ok(());
    }
    let refused = queries.query(state).with_staged_changes(
        &RulesSource::Rule(ENTRY_COUNTER_RULE),
        CauseRef::Rule(ENTRY_COUNTER_RULE),
        std::slice::from_ref(event),
        |preview| {
            Ok(arriving
                .iter()
                .copied()
                .filter(|(object, kind)| !can_receive(preview, *object, *kind))
                .collect::<Vec<_>>())
        },
    )?;
    if refused.is_empty() {
        return Ok(());
    }
    let strip = |object: &mut ObjectState| {
        let id = object.id;
        object
            .counters
            .retain(|kind, _| !refused.contains(&(id, *kind)));
    };
    if let MagicEventKind::ZoneChanged(batch) = event {
        for transition in &mut batch.transitions {
            for successor in &mut transition.successors {
                strip(&mut successor.object);
            }
        }
    } else if let MagicEventKind::ObjectCreated { object, .. } = event {
        strip(object);
    }
    Ok(())
}
