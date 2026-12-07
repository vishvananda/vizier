//! Mana value bounds in Aura enchant restrictions.
#[cfg(test)]
#[path = "compiler_aura_mana_value_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::enchant_mana_value_cap_is_a_typed_permanent_target();
}
