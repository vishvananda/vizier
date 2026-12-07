//! Preserve simultaneous chapter crossings before the final Saga sacrifice.

#[test]
fn both_crossed_chapters_resolve_before_sacrifice() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "saga-final-sacrifice-migration-original",
        include_bytes!("testdata/saga-final-sacrifice-migration-original.mtg").as_slice(),
        include_str!("testdata/saga-final-sacrifice-migration-original.check"),
    )]);
}

#[test]
fn final_drawing_chapter_resolves_before_sacrifice() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "saga-final-draw-sacrificed-original",
        include_bytes!("testdata/saga-final-draw-sacrificed-original.mtg").as_slice(),
        include_str!("testdata/saga-final-draw-sacrificed-original.check"),
    )]);
}

#[test]
fn a_single_lore_write_leaves_the_saga_while_crossed_chapters_wait() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "saga-crossed-chapters-original",
        include_bytes!("testdata/saga-crossed-chapters-original.mtg").as_slice(),
        include_str!("testdata/saga-crossed-chapters-original.check"),
    )]);
}
