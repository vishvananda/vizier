mod tests {
    use crate::*;
    use vizier_rules::ProgramKind;

    #[test]
    fn decodes_only_the_canonical_spend_as_shape() {
        let program = crate::runtime_test_support::static_mana_spend_as_program(
            ManaKind::White,
            ManaKind::Red,
        );
        assert_eq!(
            decode_static_mana_permission(&program),
            Ok(StaticManaPermission::SpendAs {
                actual: ManaKind::White,
                allowed_as: ManaKind::Red,
            })
        );

        let mut invalid = program;
        invalid.kind = ProgramKind::Resolution;
        assert_eq!(
            decode_static_mana_permission(&invalid),
            Err(StaticManaPermissionError)
        );
    }
}
