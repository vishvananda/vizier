//! Current-top visibility and casting preserve both recipient boundaries.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn current_library_top_look_cases_agree_through_player_view() {
    crate::case_foundation_tests::case_foundation_agrees_through_both_recipient_views();
    crate::player_view_library_reveal_tests::canonical_and_foundation_actions_agree_through_player_view();
    crate::player_view_entry_mill_tests::entry_mill_foundations_agree_through_player_view();
    compare_cases(&[
        ("foundation/05-effects/library-top-look", 0),
        ("foundation/05-effects/library-top-look-control", 0),
        ("foundation/05-effects/library-top-look-changing-top", 0),
        ("foundation/05-effects/library-top-look-near-miss", 0),
        ("foundation/05-effects/library-top-look-empty", 0),
    ]);
}

#[test]
fn current_library_top_cast_cases_agree_through_player_view() {
    crate::player_view_airbend_tests::airbend_targeting_and_bounded_entry_use_recipient_roots();
    crate::case_foundation_tests::case_library_types_agree_through_both_recipient_views();
    crate::player_view_library_reveal_tests::goblin_spy_canonical_case_agrees_through_both_boundaries();
    compare_cases(&[
        ("foundation/05-effects/library-top-cast-buried", 1),
        ("foundation/05-effects/library-top-cast-inactive", 1),
        ("foundation/05-effects/library-top-cast-near-miss", 1),
        ("foundation/05-effects/library-top-cast-other-subtype", 0),
        ("foundation/05-effects/library-top-cast-subtype", 0),
        ("foundation/05-effects/library-top-cast-timing", 1),
        ("sets/CLB/korlessa-scale-singer", 0),
    ]);
}

#[path = "player_view_library_permission_root_tests.rs"]
mod roots;
