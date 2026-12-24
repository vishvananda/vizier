use super::{CounterKindId, EventApplyError, GameInt};

pub(crate) const LOYALTY_COUNTER: CounterKindId = CounterKindId(37);
pub(crate) const DEFENSE_COUNTER: CounterKindId = CounterKindId(250);

/// Damage removes counters of these kinds from a permanent: loyalty from a
/// planeswalker (rule 120.3c) and defense from a battle (rule 120.3h). Only
/// such a permanent holds them.
pub(crate) const DAMAGE_COUNTERS: [CounterKindId; 2] = [LOYALTY_COUNTER, DEFENSE_COUNTER];

pub(crate) fn reduce_loyalty(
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
