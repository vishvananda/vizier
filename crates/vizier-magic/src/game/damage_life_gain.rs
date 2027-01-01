//! Apply the life gain from damage that survived prevention.

use std::collections::BTreeMap;

use super::EngineFault;
use super::life_replacement::GainOutcome;
use super::query_environment::RulesEnvironment;
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, MagicState,
    ObjectReference,
};
use vizier_core::{CheckedI64, PlayerId};

/// The lifelink gains of one damage event of a boundary plan, as the plan
/// read them. The staging of that damage takes them and reads no source again.
#[derive(Debug, Clone)]
pub(super) struct PlannedLifelink {
    assignments: Vec<DamageSourceAssignment>,
    pub(super) gains: Gains,
}

/// Each source with lifelink gives one gain to one player.
pub(super) type Gains = Vec<(PlayerId, CheckedI64)>;

/// Read the gains of each damage event, in order.
pub(super) fn planned<'a>(
    query: super::query::RulesQuery<'_>,
    events: impl IntoIterator<Item = &'a MagicEventKind>,
) -> Result<Vec<PlannedLifelink>, EngineFault> {
    let mut planned = Vec::new();
    for event in events {
        let MagicEventKind::DamageDealt(damage) = event else {
            continue;
        };
        planned.push(PlannedLifelink {
            assignments: damage.assignments.clone(),
            gains: amounts(query, damage)?,
        });
    }
    Ok(planned)
}

/// The gains of `damage`: the planned ones, or a reading of its sources where
/// no plan held the event.
pub(super) fn gains_of(
    query: super::query::RulesQuery<'_>,
    planned: &mut Vec<PlannedLifelink>,
    damage: &DamageEvent,
) -> Result<Gains, EngineFault> {
    match planned
        .iter()
        .position(|entry| entry.assignments == damage.assignments)
    {
        Some(index) => Ok(planned.remove(index).gains),
        None => amounts(query, damage),
    }
}

#[cfg(test)]
pub(super) fn gain_events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    damage: &DamageEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let gains = amounts(queries.query(state), damage)?;
    events(state, queries, &gains)
}

pub(super) fn events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    gains: &[(PlayerId, CheckedI64)],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = queries.query(state);
    let mut events = Vec::new();
    for &(player, amount) in gains {
        let Some(event) =
            super::trigger_life::change_after(query, events.iter(), player, amount.get())?
        else {
            continue;
        };
        // The plan of the damage already holds the draws of this gain.
        if super::life_replacement::draws_instead(query, player)? {
            continue;
        }
        // A gain from damage waits for no answer, so a rule of another player
        // applies here (rule 614.1a).
        let event = match super::life_replacement::others_outcome(query, player)? {
            None | Some(GainOutcome::Draw) => Some(event),
            Some(GainOutcome::Nothing) => None,
            Some(GainOutcome::Lose) => {
                let MagicEventKind::LifeChanged { before, after, .. } = &event else {
                    return Err(EngineFault::InvalidResolutionEffect);
                };
                let gained = after
                    .get()
                    .checked_sub(before.get())
                    .ok_or(EngineFault::LifeOverflow)?;
                super::trigger_life::change_after(query, events.iter(), player, -gained)?
            }
        };
        events.extend(event);
    }
    Ok(events)
}

pub(super) fn amounts(
    query: super::query::RulesQuery<'_>,
    damage: &DamageEvent,
) -> Result<Vec<(PlayerId, CheckedI64)>, EngineFault> {
    let Some(keyword) = query.pack.catalog().registries.keywords.id_for("Lifelink") else {
        return Ok(Vec::new());
    };
    // CR 118.9: each source's lifelink damage is a separate life-gain event.
    let mut gains = BTreeMap::<ObjectReference, (PlayerId, CheckedI64)>::new();
    for assignment in &damage.assignments {
        // A batch can carry damage from both a parent game and a subgame.
        // Restrict it before reading a source through this game's query.
        let mut recipients = assignment
            .recipients
            .iter()
            .filter(|recipient| super::damage_triggers::recipient_in_game(query, recipient))
            .peekable();
        if recipients.peek().is_none() {
            continue;
        }
        let Some(controller) = source_with_lifelink(query, &assignment.source, keyword)? else {
            continue;
        };
        let (_, total) = gains
            .entry(assignment.source.clone())
            .or_insert((controller, CheckedI64::ZERO));
        for recipient in recipients {
            let amount = match recipient {
                DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => {
                    *amount
                }
            };
            *total = total
                .checked_add(amount)
                .map_err(|_| EngineFault::LifeOverflow)?;
        }
    }
    Ok(gains
        .into_values()
        .filter(|(player, amount)| *amount > CheckedI64::ZERO && query.player(*player).is_some())
        .collect())
}

fn source_with_lifelink(
    query: super::query::RulesQuery<'_>,
    source: &ObjectReference,
    keyword: vizier_content_magic::KeywordAbilityId,
) -> Result<Option<PlayerId>, EngineFault> {
    // An emblem can deal damage, but it has no keyword characteristics.
    if query
        .reference_object(source)
        .is_some_and(|object| matches!(object.role, crate::state::ObjectRole::Emblem { .. }))
    {
        return Ok(None);
    }
    match source {
        ObjectReference::Live(object) => {
            let characteristics = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok(characteristics
                .keywords
                .contains(&keyword)
                .then(|| query.controller(*object))
                .flatten())
        }
        ObjectReference::LastKnown(last_known) => {
            Ok(query.last_known(*last_known).and_then(|known| {
                known
                    .characteristics
                    .keywords
                    .contains(&keyword)
                    .then_some(known.characteristics.controller)
                    .flatten()
            }))
        }
    }
}
