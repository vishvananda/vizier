use vizier_core::PlayerId;

use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};

pub(super) fn controlled_distinct_power_count<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    let engine = engine.into();
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::Characteristics)?;
    vizier_engine::query_distinct::count(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
        None,
        |object| -> Result<Option<i64>, EngineFault> {
            let Some(ObjectRole::Permanent(permanent)) =
                engine.object(*object).map(|object| &object.role)
            else {
                return Ok(None);
            };
            if permanent.phased_out {
                return Ok(None);
            }
            let current = engine
                .current_characteristics(*object)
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
    .map_err(|_| EngineFault::Characteristics)
}

#[cfg(test)]
fn distinct_power_count(powers: impl IntoIterator<Item = i64>) -> Result<i64, EngineFault> {
    let values = powers.into_iter().collect::<Vec<_>>();
    vizier_engine::query_distinct::count(values, None, |value| Ok::<_, ()>(Some(value)))
        .map_err(|_| EngineFault::Characteristics)
}

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::distinct_power_count_ignores_duplicate_values();
    tests::distinct_power_count_includes_zero_and_negative_values();
}

#[cfg(test)]
mod tests {
    use super::distinct_power_count;

    pub(super) fn distinct_power_count_ignores_duplicate_values() {
        assert!(distinct_power_count([1, 1, 2, 3, 3]).is_ok_and(|count| count == 3));
    }

    pub(super) fn distinct_power_count_includes_zero_and_negative_values() {
        assert!(distinct_power_count([-1, 0, 0, 2]).is_ok_and(|count| count == 3));
    }
}
