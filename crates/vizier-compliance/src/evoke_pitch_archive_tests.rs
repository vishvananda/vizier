//! Preserve the green-card exile cost when the public witness uses black.

#[test]
fn hypothetical_green_evoke_exiles_a_green_artifact() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "evoke-pitch-green-original",
        include_bytes!("testdata/evoke-pitch-green-original.mtg").as_slice(),
        include_str!("testdata/evoke-pitch-green-original.check"),
    )]);
}
