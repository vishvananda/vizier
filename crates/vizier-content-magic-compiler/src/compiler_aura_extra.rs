#[cfg(test)]
#[path = "compiler_aura_extra_assigned_tests.rs"]
mod assigned_tests;

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    assigned_tests::enchant_nonbasic_land_reuses_the_typed_nonbasic_land_predicate();
}
