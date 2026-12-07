//! Current battlefield creature power, shared by all ferocious conditions.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::PlayerId;
use vizier_engine::query_aggregate::{self, Error, Reduction};

pub(super) fn count(
    query: RulesQuery<'_>,
    player: PlayerId,
    threshold: i64,
) -> Result<i64, EngineFault> {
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
        |id| {
            let Some(ObjectRole::Permanent(permanent)) =
                query.object(*id).map(|object| &object.role)
            else {
                return Ok(None);
            };
            if permanent.phased_out {
                return Ok(None);
            }
            let current = query
                .current_characteristics(*id)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok((current.controller == Some(player)
                && current.type_line.card_types.contains(&creature)
                && current.power.is_some_and(|power| power.get() >= threshold))
            .then_some(1))
        },
    )
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => EngineFault::ProgramEvaluation,
    })
}

#[cfg(test)]
#[path = "creature_power_tests.rs"]
pub(crate) mod tests;
