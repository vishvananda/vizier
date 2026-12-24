//! Scalar library choices retain their original one-card and scry semantics.
#[test]
fn scalar_search_and_scry_cases_agree_through_both_adapters() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/05-effects/basic-land-search-selects-a-single-card",
            0,
        ),
        ("foundation/05-effects/disappear-end-step-scry", 0),
        ("foundation/07-turn/hag-upkeep-scry-order", 0),
        ("sets/JOU/sigiled-skink", 0),
        ("sets/LEG/untamed-wilds", 0),
        ("sets/LTR/lothlorien-lookout", 0),
        ("sets/M21/spined-megalodon", 0),
        ("sets/TMT/insectoid-exterminator", 0),
    ]);
}

#[test]
fn typecycling_searches_agree_through_both_adapters() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("sets/DSK/bedhead-beastie", 0),
        ("sets/DSK/shepherding-spirits", 0),
        ("sets/J25/shardless-outlander", 0),
    ]);
}

#[test]
fn subtype_library_search_agrees_through_both_adapters() {
    crate::player_view_retained_cost_tests::compare_cases(&[(
        "foundation/library-movement/entry-moves-to-hand",
        0,
    )]);
}
