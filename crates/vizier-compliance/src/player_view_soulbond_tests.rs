//! Both recipient paths wire-round-trip views and bind issued choice/action handles.
pub(crate) fn assert_pairing_cases() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/soulbond-source-enters", 0),
        ("foundation/05-effects/soulbond-partner-enters", 0),
        ("foundation/05-effects/soulbond-declines", 0),
        ("foundation/05-effects/soulbond-partner-leaves", 0),
    ]);
}

pub(crate) fn assert_copy_cases() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/soulbond-copy-values", 0),
        ("foundation/05-effects/soulbond-copy-exile", 0),
        ("foundation/05-effects/soulbond-copy-unpaired", 0),
    ]);
}

pub(crate) fn assert_exemplar_case() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/VOC/mirage-phalanx", 0)]);
}

#[path = "player_view_soulbond_root.rs"]
pub(crate) mod roots;
