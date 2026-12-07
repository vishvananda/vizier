//! Teamwork payments must execute through issued recipient payment handles.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn teamwork_costs_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/teamwork-conditional-discard", 0),
        ("foundation/02-casting/teamwork-conditional-pump", 0),
        ("foundation/02-casting/teamwork-conditional-exile", 0),
        ("foundation/02-casting/teamwork-conditional-damage", 0),
        (
            "foundation/02-casting/teamwork-declined-rejects-high-mana-value",
            1,
        ),
        ("foundation/02-casting/teamwork-rejects-zero-targets", 1),
        ("foundation/02-casting/teamwork-rejects-three-targets", 1),
        ("foundation/02-casting/teamwork-only-expensive-target", 0),
        ("foundation/02-casting/teamwork-pump-expires", 0),
        ("foundation/02-casting/teamwork-combined-power", 0),
        ("foundation/02-casting/teamwork-single-exceeds", 0),
        ("foundation/02-casting/teamwork-declined", 0),
        ("foundation/02-casting/teamwork-below-power", 1),
        ("foundation/02-casting/teamwork-already-tapped", 1),
        ("foundation/02-casting/teamwork-opponents-creature", 1),
        ("foundation/02-casting/teamwork-noncreature", 1),
        ("foundation/02-casting/teamwork-negative-contribution", 1),
    ]);
}

#[path = "player_view_teamwork_root_tests.rs"]
pub(crate) mod roots;
