#[cfg(test)]
#[path = "compiler_aura_packet_admission_tests.rs"]
mod admission_tests;
#[cfg(test)]
#[path = "compiler_aura_rule_packet_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    admission_tests::attached_creature_count_and_human_keyword_are_catalog_admissible();
    admission_tests::aura_mechanics_round_trip_through_cardpack_and_rules_text();
}
