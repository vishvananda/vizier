#[path = "compiler_static_other_subtype_power_toughness_tests.rs"]
pub(crate) mod tests;

pub(super) fn assert_test_contract() {
    tests::assert_other_subtype_lord_compiles_each_plain_modifier();
    crate::compiler_static_other_subtype_keyword::assert_test_contract();
}
