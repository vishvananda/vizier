//! Upkeep surveil composes the existing step trigger and surveil effect owners.

#[cfg(test)]
#[path = "compiler_surveil_upkeep_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_upkeep_surveil_contract() {
    tests::upkeep_surveil_compiles_roundtrips_and_renders_without_card_identity();
}
