use super::{CounterKindId, EventApplyError, GameInt};

pub(crate) const LOYALTY_COUNTER: CounterKindId = CounterKindId(37);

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
