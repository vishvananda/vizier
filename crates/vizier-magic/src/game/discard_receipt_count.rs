//! Bounded count of unique requested object incarnations in committed receipts.
use std::collections::BTreeSet;

pub(super) fn plus_bonus<T: Copy + Ord>(
    requested: &[T],
    actual: impl IntoIterator<Item = T>,
    bonus: u32,
    maximum: u32,
) -> Option<i64> {
    let requested = requested.iter().copied().collect::<BTreeSet<_>>();
    let discarded = actual
        .into_iter()
        .filter(|object| requested.contains(object))
        .collect::<BTreeSet<_>>();
    let total = i64::try_from(discarded.len())
        .ok()?
        .checked_add(i64::from(bonus))?;
    (total <= i64::from(maximum)).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::plus_bonus;
    #[test]
    fn distinct_requested_receipts_are_counted_once_and_bounded() {
        assert_eq!(plus_bonus(&[1, 2, 2, 3], [1, 2, 2, 4], 1, 3), Some(3));
        assert_eq!(plus_bonus(&[1, 2, 2, 3], [1, 2, 2, 4], 1, 2), None);
        assert_eq!(plus_bonus::<u8>(&[], [], 1, 1), Some(1));
        assert_eq!(plus_bonus::<u8>(&[], [], 1, 0), None);
        assert_eq!(plus_bonus::<u8>(&[], [], 0, 0), Some(0));
        assert_eq!(plus_bonus(&[1], [1], 2, 3), Some(3));
    }
}
