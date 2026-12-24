#[cfg(test)]
#[path = "compiler_activated_aura_type_grant_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::compiles_attached_and_shared_creature_type_keyword_grant();
}
