//! The madness foundation and exact exemplars share native and recipient execution.
use crate::player_view_retained_cost_tests::compare_cases;

pub(super) fn madness_foundation_and_exemplars_agree_through_player_view() {
    compare_cases(&[
        ("sets/TOR/frantic-purification", 0),
        ("sets/TSP/dark-withering", 0),
        ("sets/MH2/hell-mongrel", 0),
        ("sets/SOI/senseless-rage", 0),
        ("sets/SOI/just-the-wind", 0),
        ("sets/EMN/distemper-of-the-blood", 0),
        ("sets/EMN/insatiable-gorgers", 1),
        ("sets/MH2/blazing-rootwalla", 1),
        ("foundation/02-casting/madness-foundation-creature", 0),
        ("foundation/02-casting/madness-foundation-decline", 0),
        ("foundation/02-casting/madness-foundation-draw", 0),
        ("foundation/02-casting/madness-foundation-near-miss", 0),
        ("foundation/02-casting/madness-foundation-opponent-turn", 0),
        ("foundation/02-casting/madness-foundation-targets", 0),
        (
            "foundation/02-casting/madness-foundation-waits-for-trigger",
            1,
        ),
        ("foundation/02-casting/madness-foundation-variable", 0),
        (
            "foundation/02-casting/madness-foundation-variable-unpayable",
            1,
        ),
        ("foundation/02-casting/madness-foundation-zero", 0),
        ("sets/MH2/kitchen-imp", 0),
        ("sets/PLC/reckless-wurm", 0),
        ("sets/SOI/broken-concentration", 0),
        ("sets/TOR/obsessive-search", 0),
    ]);
}
