use super::target_group_tap::set_tapped_requires_legal_target_group;

pub(crate) fn assert_ranged_tap_targets_use_the_legal_target_decoder() {
    assert!(set_tapped_requires_legal_target_group(false, Some(2)));
    assert!(!set_tapped_requires_legal_target_group(false, Some(1)));
    assert!(!set_tapped_requires_legal_target_group(false, None));
    assert!(set_tapped_requires_legal_target_group(true, None));
}
