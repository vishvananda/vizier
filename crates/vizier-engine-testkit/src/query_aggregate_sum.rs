//! Contract for signed qualified totals used by game-owned numeric conditions.
use vizier_engine::query_aggregate::{Error, Reduction, integer};

pub(crate) fn signed_total_includes_negative_values_and_refuses_overflow() {
    assert_eq!(
        integer(
            [Some(5), None, Some(-2), Some(0), Some(3)],
            None,
            Reduction::Sum,
            Ok::<_, ()>
        ),
        Ok(6)
    );
    assert_eq!(
        integer([], None, Reduction::Sum, Ok::<Option<i64>, ()>),
        Ok(0)
    );
    assert_eq!(
        integer([Some(i64::MAX), Some(1)], None, Reduction::Sum, Ok::<_, ()>),
        Err(Error::Overflow)
    );
    assert_eq!(
        integer(
            [Some(i64::MIN), Some(-1)],
            None,
            Reduction::Sum,
            Ok::<_, ()>
        ),
        Err(Error::Overflow)
    );
}
