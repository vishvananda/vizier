//! Keep exact synthetic variants privately when no admitted printed card can
//! express the same edge shape. Printed Persist, Vanishing, and Reinforce
//! controls remain in the public authored corpus.

#[test]
pub(crate) fn multiple_persist_instances_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.persist.multiple-original",
        include_bytes!("testdata/foundation-persist-vanishing-original/persist-multiple.mtg"),
        include_str!("testdata/foundation-persist-vanishing-original/persist-multiple.check"),
    )]);
}

#[test]
fn vanishing_wrong_counter_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.vanishing.wrong_counter-original",
        include_bytes!(
            "testdata/foundation-persist-vanishing-original/vanishing-wrong-counter.mtg"
        ),
        include_str!(
            "testdata/foundation-persist-vanishing-original/vanishing-wrong-counter.check"
        ),
    )]);
}

#[test]
fn land_with_reinforce_three_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.reinforce.land_three_counters",
        include_bytes!(
            "testdata/foundation-persist-vanishing-original/reinforce-land-three-counters.mtg"
        ),
        include_str!(
            "testdata/foundation-persist-vanishing-original/reinforce-land-three-counters.check"
        ),
    )]);
}
