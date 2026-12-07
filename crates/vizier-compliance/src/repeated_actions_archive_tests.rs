//! Keep the exact zero-cost activation and same-object keyword instances.

macro_rules! original {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(
                "testdata/printed-repeated-actions-original/",
                $name,
                ".mtg"
            ))
            .as_slice(),
            include_str!(concat!(
                "testdata/printed-repeated-actions-original/",
                $name,
                ".check"
            )),
        )
    };
}

#[test]
fn repeated_actions_preserve_exact_hypothetical_facts() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        original!("battle-cry"),
        original!("exhaust-near-miss"),
        original!("extort"),
        original!("myriad"),
    ]);
}

#[test]
fn repeated_draw_modes_preserve_three_separate_draws() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "repeat-modes-draw-original",
        include_bytes!("testdata/repeat-modes-draw-original.mtg").as_slice(),
        include_str!("testdata/repeat-modes-draw-original.check"),
    )]);
}
