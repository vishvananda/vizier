//! Preserve exact historical hypothetical edges beside their printed public siblings.
//!
//! The pinned full-face print audit found no same-card Transform/Convert split, no
//! variable-X Disguise, and no all-color instant/sorcery-only Conspire grant.
//! Public coverage remains on Jetfire, Arno Dorian, and Raiding Schemes.

#[test]
fn irreducible_synthetic_edges_replay_at_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "convert-transform-equivalence-original",
            include_bytes!("testdata/convert-transform-equivalence-original.mtg").as_slice(),
            include_str!("testdata/convert-transform-equivalence-original.check"),
        ),
        (
            "disguise-generic-turn-up-original",
            include_bytes!("testdata/disguise-generic-turn-up-original.mtg").as_slice(),
            include_str!("testdata/disguise-generic-turn-up-original.check"),
        ),
        (
            "disguise-variable-turn-up-original",
            include_bytes!("testdata/disguise-variable-turn-up-original.mtg").as_slice(),
            include_str!("testdata/disguise-variable-turn-up-original.check"),
        ),
        (
            "prepared-entry-trigger-original",
            include_bytes!("testdata/prepared-entry-trigger-original.mtg").as_slice(),
            include_str!("testdata/prepared-entry-trigger-original.check"),
        ),
        (
            "conspire-grant-instant-sorcery-near-miss-original",
            include_bytes!("testdata/conspire-grant-instant-sorcery-near-miss-original.mtg")
                .as_slice(),
            include_str!("testdata/conspire-grant-instant-sorcery-near-miss-original.check"),
        ),
    ]);
}
