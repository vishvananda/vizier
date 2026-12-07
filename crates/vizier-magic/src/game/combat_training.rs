//! CR 702.149: compare current power across the simultaneous declaration only.
use super::{EngineFault, MagicEngine};
use vizier_core::ObjectId;

pub(super) fn matches(
    engine: &MagicEngine,
    source: ObjectId,
    attackers: &[ObjectId],
) -> Result<bool, EngineFault> {
    if !attackers.contains(&source) {
        return Ok(false);
    }
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::Characteristics)?;
    let own = engine
        .current_characteristics(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(power) = own.power else {
        return Ok(false);
    };
    for other in attackers {
        if *other == source {
            continue;
        }
        let current = engine
            .current_characteristics(*other)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.type_line.card_types.contains(&creature)
            && current.power.is_some_and(|other_power| other_power > power)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "combat_training_tests.rs"]
pub(super) mod tests;
