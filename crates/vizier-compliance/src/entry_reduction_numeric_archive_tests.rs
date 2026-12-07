//! The exact five-row synthetic reduction matrix remains private because the
//! -0/-3 and -4/-2 rows have no printed counterparts. The public case keeps
//! printed opponent-current-controller reduction proofs for the supported rows.

#[test]
fn original_numeric_matrix_remains_a_paired_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.effects.entry_opponent_reduction_variants-original-numeric-matrix",
        include_bytes!("testdata/entry-opponent-reduction-variants-original/original.mtg"),
        include_str!("testdata/entry-opponent-reduction-variants-original/original.check"),
    )]);
}
