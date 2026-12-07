pub(crate) fn assert_packet_contracts() {
    crate::compiler_conditional_color_tests::tests::attached_vigilance_preserves_its_selector_and_condition();
    crate::compiler_conditional_color_tests::tests::assigned_abzan_runemark_compiles_and_renders_its_full_oracle_text();
    crate::compiler_static_attached_activation_restriction::tests::attached_permanent_activated_ability_restriction_is_typed_and_renderable();
    crate::compiler_static_attached_permanent_restrictions::assert_packet_contracts();
}
