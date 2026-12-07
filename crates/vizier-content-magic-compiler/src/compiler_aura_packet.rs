#[cfg(test)]
#[path = "compiler_aura_packet_admission_tests.rs"]
mod admission_tests;
#[cfg(test)]
#[path = "compiler_aura_rule_packet_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::attached_creature_count_and_conditional_human_first_strike_compile_typed();
    tests::attached_keyword_loss_and_control_compile_to_existing_static_effects();
    tests::shimmerwilds_growth_oracle_compiles_as_an_attached_chosen_color_mana_trigger();
    admission_tests::attached_creature_count_and_human_keyword_are_catalog_admissible();
    admission_tests::aura_mechanics_round_trip_through_cardpack_and_rules_text();
}
