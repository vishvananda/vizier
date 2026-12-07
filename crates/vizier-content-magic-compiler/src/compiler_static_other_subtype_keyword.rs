#[path = "compiler_static_other_subtype_keyword_tests.rs"]
mod tests;

pub(super) fn assert_test_contract() {
    tests::other_subtype_keyword_grant_uses_the_controlled_other_selector();
    tests::explicit_creature_subject_preserves_the_subtype();
}
