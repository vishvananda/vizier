#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    attachment::tests::aura_reattachment_activation_uses_a_creature_target();
    target_block_restriction::tests::targeted_activated_block_restriction_is_typed_and_renderable();
    crate::compiler_activated_aura_control::assert_packet_contracts();
    crate::compiler_activated_granted_sacrifice_draw::assert_packet_contracts();
    aura::assert_packet_contracts();
    aura_attached::compiles_and_renders_the_full_attached_aura_oracle_text();
    source_return::assert_test_contract();
    attached_attack::tests::compiles_nettling_curse_trigger_and_activated_attack_requirement();
    attached_pump::tests::tapped_attached_source_pumps_the_enchanted_creature();
    copy_target::tests::compiles_oracle_activated_copy_on_an_enchanted_creature();
    copy_target::tests::compiles_assigned_dual_casting_oracle_identity();
    self_keyword::tests::activated_trample_grant_is_a_temporary_source_keyword();
    attached_effect_tests::compiles_deviant_glee_and_flowstone_embrace_attached_effects();
}

#[cfg(test)]
pub(crate) fn assert_target_copy_contract() {
    copy_target::tests::preserves_colors_roundtrips_and_rejects_changed_contracts();
}

#[cfg(test)]
pub(crate) fn assert_aura_foundation() {
    aura_intrinsics::tests::packet_oracles_round_trip();
}
