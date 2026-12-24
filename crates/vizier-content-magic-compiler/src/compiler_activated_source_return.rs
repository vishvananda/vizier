#[cfg(test)]
#[path = "compiler_activated_source_return_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
pub(super) fn assert_test_contract() {
    tests::assert_discard_cost_is_preserved_when_source_returns_to_owners_hand();
}
