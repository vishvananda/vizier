//! Shared counter qualification for continuous selectors and counted draws.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ObjectState, ZoneKind};
use vizier_content_magic::CounterKind;
use vizier_core::PlayerId;
use vizier_engine::query_aggregate::{self, Error, Reduction};

pub(crate) fn has_counter(object: &ObjectState, counter: CounterKind) -> bool {
    !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        && object
            .counters
            .get(&super::source_counter::kind_id(counter))
            .is_some_and(|amount| amount.get() > 0)
}

pub(super) fn count(
    query: RulesQuery<'_>,
    player: PlayerId,
    counter: i64,
) -> Result<i64, EngineFault> {
    query.player(player).ok_or(EngineFault::ProgramEvaluation)?;
    let counter = CounterKind::from_runtime_tag(counter).ok_or(EngineFault::ProgramEvaluation)?;
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::Characteristics)?;
    query_aggregate::integer(
        query.objects_in(query.location(ZoneKind::Battlefield, None)),
        None,
        Reduction::Sum,
        |object| {
            let object_state = query
                .object(*object)
                .ok_or(EngineFault::ProgramEvaluation)?;
            if !has_counter(object_state, counter) {
                return Ok(None);
            }
            let current = query
                .current_characteristics(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok((current.controller == Some(player)
                && current.type_line.card_types.contains(&creature))
            .then_some(1))
        },
    )
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => EngineFault::ProgramEvaluation,
    })
}

#[cfg(test)]
#[path = "countered_creatures_tests.rs"]
pub(crate) mod tests;
