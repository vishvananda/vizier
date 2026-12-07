//! Source entry surveil reuses the spell and activated surveil effect.

#[cfg(test)]
#[path = "compiler_surveil_land_entry_tests.rs"]
mod land_tests;

#[cfg(test)]
#[path = "compiler_surveil_entry_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_entry_surveil_contract() {
    land_tests::assert_land_entry_surveil_contract();
    tests::assert_entry_surveil_contract();
}
