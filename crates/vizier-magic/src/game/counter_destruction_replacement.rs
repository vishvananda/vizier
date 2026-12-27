//! "If another creature you control with a +1/+1 counter on it would be
//! destroyed, instead remove all +1/+1 counters from it and all damage already
//! dealt to it is healed" (rule 614.1a).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{CounterKind, StaticRestriction};
use vizier_core::ObjectId;

use super::EngineFault;
use super::counter_replacement::count;
use super::query::RulesQuery;
use super::source_counter::kind_id;
use crate::state::{GameInt, MagicEventKind};

/// The permanents whose rule can replace the destruction of `target`.
pub(super) fn sources(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Result<Vec<ObjectId>, EngineFault> {
    if count(query, target, CounterKind::PlusOnePlusOne) <= GameInt::ZERO {
        return Ok(Vec::new());
    }
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    let characteristics = query
        .current_characteristics_shared(target)
        .map_err(|_| EngineFault::Characteristics)?;
    if !creature.is_some_and(|id| characteristics.type_line.card_types.contains(&id)) {
        return Ok(Vec::new());
    }
    let controller = query.controller(target);
    let mut sources = query
        .live_static_restrictions()?
        .iter()
        .filter(|restriction| {
            restriction.restriction == StaticRestriction::CountersReplaceDestruction
                && restriction.source != target
                && query.controller(restriction.source) == controller
        })
        .map(|restriction| restriction.source)
        .collect::<Vec<_>>();
    sources.sort_unstable();
    sources.dedup();
    Ok(sources)
}

/// The removal of every +1/+1 counter.
pub(super) fn remove_counters(query: RulesQuery<'_>, target: ObjectId) -> MagicEventKind {
    MagicEventKind::ObjectCounterChanged {
        object: target,
        kind: kind_id(CounterKind::PlusOnePlusOne),
        before: count(query, target, CounterKind::PlusOnePlusOne),
        after: GameInt::ZERO,
        by: None,
    }
}
