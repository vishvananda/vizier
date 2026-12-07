//! Historical attack power is sampled after declaration, never at resolution.
use super::{EngineFault, MagicEngine};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    engine: &MagicEngine,
    controller: PlayerId,
    attackers: &[ObjectId],
    threshold: i64,
) -> Result<bool, EngineFault> {
    let mut total = 0_i64;
    for attacker in attackers {
        if engine.controller(*attacker) != Some(controller) {
            continue;
        }
        let current = engine
            .current_characteristics(*attacker)
            .map_err(|_| EngineFault::Characteristics)?;
        if engine.is_current_creature(*attacker) {
            total = total
                .checked_add(current.power.map_or(0, vizier_core::CheckedI64::get))
                .ok_or(EngineFault::Characteristics)?;
        }
    }
    Ok(total >= threshold)
}

#[cfg(test)]
#[path = "combat_pack_tactics_tests.rs"]
pub(super) mod tests;
