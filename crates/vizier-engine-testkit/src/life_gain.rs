use vizier_engine::life_gain::{LifeGainError, increase_life_gain};

pub(crate) fn additive_gain_contract() {
    assert_eq!(increase_life_gain(3, [1]), Ok(4));
    assert_eq!(increase_life_gain(1, [2, 3]), Ok(6));
    assert_eq!(increase_life_gain(1, [3, 2]), Ok(6));
    assert_eq!(increase_life_gain(4, []), Ok(4));
    assert_eq!(increase_life_gain(0, [2, 3]), Ok(0));
    assert_eq!(increase_life_gain(-4, [2, 3]), Ok(-4));
    assert_eq!(increase_life_gain(4, [0]), Ok(4));
    assert_eq!(
        increase_life_gain(1, [-1]),
        Err(LifeGainError::InvalidIncrease)
    );
    assert_eq!(
        increase_life_gain(i64::MAX, [1]),
        Err(LifeGainError::Overflow)
    );
    assert_eq!(
        increase_life_gain(1, [i64::MAX]),
        Err(LifeGainError::Overflow)
    );
}
