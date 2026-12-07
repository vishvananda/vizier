//! Expire stored records using the game's lifetime predicate.

/// Propose a replacement only when at least one record expires. The caller
/// supplies the current records, including preceding changes in its batch,
/// and commits the returned replacement through its ordinary event reducer.
/// Surviving records keep their order, identity, provenance and value.
#[must_use]
pub fn expired_designations<D: Clone>(
    current: &[D],
    mut expires: impl FnMut(&D) -> bool,
) -> Option<Vec<D>> {
    let mut remaining = current.iter();
    let first_expired = remaining.position(&mut expires)?;
    // The predicate can be stateful: inspect every record exactly once, in
    // order, and allocate a replacement only after finding an expiration.
    let mut after = current[..first_expired].to_vec();
    after.extend(remaining.filter(|record| !expires(record)).cloned());
    Some(after)
}

#[cfg(test)]
mod tests {
    use super::expired_designations;

    #[test]
    fn expiration_preserves_order_and_calls_the_predicate_once_per_record() {
        let records = [0_u8, 1, 2, 3];
        for expired in 0_u8..16 {
            let mut inspected = Vec::new();
            let after = expired_designations(&records, |record| {
                inspected.push(*record);
                expired & (1 << record) != 0
            });
            assert_eq!(inspected, records);
            let expected = (expired != 0).then(|| {
                records
                    .into_iter()
                    .filter(|record| expired & (1 << record) == 0)
                    .collect::<Vec<_>>()
            });
            assert_eq!(after, expected);
        }
    }
}
