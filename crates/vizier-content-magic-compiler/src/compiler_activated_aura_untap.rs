#[cfg(test)]
#[path = "compiler_activated_aura_untap_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::compiles_tap_untapped_creature_cost_for_attached_untap();
}
