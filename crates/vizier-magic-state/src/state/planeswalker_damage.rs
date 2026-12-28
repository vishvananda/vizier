use super::{CounterKindId, EventApplyError, GameInt};

pub const LOYALTY_COUNTER: CounterKindId = CounterKindId(37);
pub const DEFENSE_COUNTER: CounterKindId = CounterKindId(250);

/// Damage removes counters of these kinds from a permanent: loyalty from a
/// planeswalker (rule 120.3c) and defense from a battle (rule 120.3h). Only
/// such a permanent holds them.
pub const DAMAGE_COUNTERS: [CounterKindId; 2] = [LOYALTY_COUNTER, DEFENSE_COUNTER];

pub fn reduce_loyalty(
    before: GameInt,
    damage: GameInt,
) -> Result<Option<GameInt>, EventApplyError> {
    if before < GameInt::ZERO || damage <= GameInt::ZERO {
        return Err(EventApplyError::InvalidDamage);
    }
    let after = before
        .checked_sub(damage)
        .map_err(|_| EventApplyError::DamageOverflow)?
        .max(GameInt::ZERO);
    Ok((after > GameInt::ZERO).then_some(after))
}
