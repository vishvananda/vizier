//! Keep zero-cost, intrinsically flash alternate casts distinct from the
//! paid spell permission in the printed Borne Upon a Wind cases.

#[test]
fn intrinsic_flash_dash_returns_on_the_opponents_end_step_at_zero_cost() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "dash-opponent-end-step-original",
        include_bytes!("testdata/dash-opponent-end-step-original.mtg").as_slice(),
        include_str!("testdata/dash-opponent-end-step-original.check"),
    )]);
}

#[test]
fn intrinsic_flash_zero_warp_cannot_cast_again_even_on_its_owners_turn() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "warp-same-turn-rejected-original",
        include_bytes!("testdata/warp-same-turn-rejected-original.mtg").as_slice(),
        include_str!("testdata/warp-same-turn-rejected-original.check"),
    )]);
}
