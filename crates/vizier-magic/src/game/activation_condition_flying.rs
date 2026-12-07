use vizier_core::PlayerId;

use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};

pub(super) fn controlled_flying_creature_count<'a>(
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
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .ok_or(EngineFault::Characteristics)?;
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player)
            && current.type_line.card_types.contains(&creature)
            && current.keywords.contains(&flying)
        {
            return Ok(1);
        }
    }
    Ok(0)
}
