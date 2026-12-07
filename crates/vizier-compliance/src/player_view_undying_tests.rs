//! Undying exemplars use canonical Oracle inputs before publication normalization.
#[test]
fn canonical_undying_exemplars_resolve_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("sets/AVR/butcher-ghoul", 0),
        ("sets/DKA/nearheath-stalker", 0),
        ("sets/DKA/strangleroot-geist", 0),
        ("sets/DKA/young-wolf", 0),
        ("foundation/undying/noncreature-near-miss", 0),
        ("foundation/undying/counter-near-miss", 0),
        ("foundation/undying/successor-left", 0),
    ]);
}
