//! Apply the life gain from damage that survived prevention.

use std::collections::BTreeMap;

use super::EngineFault;
use super::query_environment::RulesEnvironment;
use crate::state::{DamageEvent, DamageRecipient, MagicEventKind, MagicState, ObjectReference};
use vizier_core::{CheckedI64, PlayerId};

pub(super) fn gain_events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    damage: &DamageEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = queries.query(state);
    let mut events = Vec::new();
    for (player, amount) in amounts(query, damage)? {
        if let Some(event) =
            super::trigger_life::change_after(query, events.iter(), player, amount.get())?
        {
            events.push(event);
        }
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
        let Some(controller) = source_with_lifelink(query, &assignment.source, keyword)? else {
            continue;
        };
        let (_, total) = gains
            .entry(assignment.source.clone())
            .or_insert((controller, CheckedI64::ZERO));
        for recipient in &assignment.recipients {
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
