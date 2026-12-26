/// A spell's zone change is observed before its turn-usage increment commits.
pub(super) fn observed_is_ordinal(previous_casts: i64, ordinal: u32) -> bool {
    ordinal > 0 && previous_casts.checked_add(1) == Some(i64::from(ordinal))
}

/// The count of one caster: ordinal `0` is each cast but the first one.
pub(super) fn observed_is_casters_ordinal(previous_casts: i64, ordinal: u32) -> bool {
    if ordinal == 0 {
        previous_casts > 0
    } else {
        observed_is_ordinal(previous_casts, ordinal)
    }
}

#[cfg(test)]
pub(super) fn assert_second_spell_matches_only_after_one_prior_cast_by_that_player() {
    assert!(!observed_is_ordinal(0, 2));
    assert!(observed_is_ordinal(1, 2));
    assert!(!observed_is_ordinal(2, 2));
    assert!(!observed_is_ordinal(i64::MAX, 2));
}
