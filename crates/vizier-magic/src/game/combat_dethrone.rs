//! CR 702.105: only a declared attack at a player tied for greatest life qualifies.
use super::{EngineFault, MagicEngine};
use crate::game::evaluator::RuntimeQueries;
use crate::state::{AttackerAssignment, DefenderRef};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    engine: &MagicEngine,
    source: ObjectId,
    attackers: &[ObjectId],
    default_defender: PlayerId,
    assignments: &[AttackerAssignment],
) -> Result<bool, EngineFault> {
    if !attackers.contains(&source) {
        return Ok(false);
    }
    let defender = match assignments.iter().find(|row| row.attacker == source) {
        Some(row) => match row.declared_defender {
            DefenderRef::Player(player) => player,
            DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => return Ok(false),
        },
        None => default_defender,
    };
    let query = engine.rules_query();
    let life = query
        .player_life_total(defender)
        .ok_or(EngineFault::TriggerPlayer)?;
    for player in query.players_in_turn_order() {
        if query
            .player_life_total(player)
            .ok_or(EngineFault::TriggerPlayer)?
            > life
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
#[path = "combat_dethrone_tests.rs"]
pub(in crate::game) mod tests;
