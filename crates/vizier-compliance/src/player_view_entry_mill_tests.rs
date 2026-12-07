//! Entry milling and optional recovery preserve paired recipient execution.
pub(super) fn entry_mill_foundations_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/entry-mill-three", 0),
        ("foundation/05-effects/entry-mill-short-library", 0),
        ("foundation/05-effects/entry-mill-opponent-controller", 0),
        ("foundation/05-effects/entry-mill-near-miss", 0),
        ("foundation/05-effects/entry-mill-recover-new-land", 0),
        ("foundation/05-effects/entry-mill-recover-old-land", 0),
        ("foundation/05-effects/entry-mill-recover-decline", 0),
        ("foundation/05-effects/entry-mill-recover-no-land", 0),
    ]);
}
