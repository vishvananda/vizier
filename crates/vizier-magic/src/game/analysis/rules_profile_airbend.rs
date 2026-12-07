//! Airbend appends its typed action to the full compiler capability registry.
pub(super) fn assert_extension_profile() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let definitions = [
        "Airbender's Reversal",
        "Glider Staff",
        "Airbending Lesson",
        "Monk Gyatso",
    ]
    .into_iter()
    .map(|name| pack.id_for_name(name).expect("published airbend exemplar"))
    .collect();
    super::validate_declared(&pack, &definitions)
        .expect("airbend uses a reviewed base and typed capabilities");
}
