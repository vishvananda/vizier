mod tests {
    use crate::*;
    use vizier_rules::{ProgramKind, RestrictionKind};

    #[test]
    fn decodes_only_the_canonical_unlimited_land_shape() {
        crate::compiler_graveyard_land_play::tests::generic_permissions_compile_render_and_round_trip();
        crate::compiler_graveyard_land_play::tests::graveyard_decoder_refuses_noncanonical_programs_and_preserves_tag();
        crate::compiler_static_land_play::tests::numeric_land_allowances_compile_render_and_round_trip_generically();
        crate::compiler_static_land_play::tests::additional_land_decoder_rejects_noncanonical_operands();
        let program = crate::runtime_test_support::constant_restriction_program(
            Vec::new(),
            RestrictionKind::UnlimitedLandPlays,
        );
        assert_eq!(
            decode_static_land_play_permission(&program),
            Ok(StaticLandPlayPermission::Unlimited)
        );

        let mut invalid = program;
        invalid.kind = ProgramKind::Resolution;
        assert_eq!(
            decode_static_land_play_permission(&invalid),
            Err(StaticLandPlayPermissionError)
        );
    }
}
