//! Preserve the former Wicked/Cursed interaction with a base-setting Role.

#[test]
fn different_controllers_wicked_and_cursed_roles_coexist() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "role-other-controller-near-miss-migration-original",
        include_bytes!("testdata/role-other-controller-near-miss-migration-original.mtg")
            .as_slice(),
        include_str!("testdata/role-other-controller-near-miss-migration-original.check"),
    )]);
}
