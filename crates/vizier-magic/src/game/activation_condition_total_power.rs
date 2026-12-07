//! Magic qualification for the kernel's checked numeric reduction.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::PlayerId;
use vizier_engine::query_aggregate::{self, Error, Reduction};

pub(super) fn total(query: RulesQuery<'_>, player: PlayerId) -> Result<i64, EngineFault> {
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
            Ok(
                if current.controller == Some(player)
                    && current.type_line.card_types.contains(&creature)
                {
                    current.power.map(vizier_core::CheckedI64::get)
                } else {
                    None
                },
            )
        },
    )
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => EngineFault::ProgramEvaluation,
    })
}

#[cfg(test)]
#[path = "activation_condition_total_power_tests.rs"]
pub(crate) mod tests;
