use vizier_core::PlayerId;

use super::RulesQuery;
use crate::game::EngineFault;

pub(super) fn player_damage_this_turn(
    engine: &RulesQuery<'_>,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    player_damage_this_turn_matching_source(engine, player, |_| true)
}

pub(super) fn player_damage_by_permanent_type_this_turn(
    engine: &RulesQuery<'_>,
    player: PlayerId,
    permanent_type: vizier_content_magic::PermanentType,
) -> Result<i64, EngineFault> {
    player_damage_this_turn_matching_source(engine, player, |types| {
        types & permanent_type.runtime_bit() != 0
    })
}

fn player_damage_this_turn_matching_source(
    engine: &RulesQuery<'_>,
    player: PlayerId,
    source_matches: impl Fn(u8) -> bool,
) -> Result<i64, EngineFault> {
    let mut total = 0_i64;
    for damage in crate::game::turn_history::player_damage_this_turn(*engine) {
        if damage.player != player || !source_matches(damage.types) {
            continue;
        }
        total = total
            .checked_add(damage.amount)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    Ok(total)
}
